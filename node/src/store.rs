use std::{ops::RangeInclusive, path::Path};

use anyhow::{Context, Result, ensure};
use kisi_chain::{Storage, keeps_certificate};
use kisi_core::{
    Address, Transaction, TransactionBody,
    block::{Block, Header},
    consensus::Certificate,
    crypto::{Hash, PublicKey, Signature},
    evm::Outcome,
    ledger::BlockResult,
    state::{Account, StateStore, StateUpdate},
};
use rusqlite::{
    Connection, OptionalExtension, Transaction as SqlTransaction, params, params_from_iter,
    types::Value,
};

const SCHEMA_VERSION: i64 = 2;

const SCHEMA: &str = "
    CREATE TABLE blocks (
        height INTEGER PRIMARY KEY,
        id BLOB NOT NULL UNIQUE,
        header BLOB NOT NULL,
        signers BLOB -- NULL if the block came without a certificate
    );
    CREATE TABLE certificates (height INTEGER PRIMARY KEY, certificate BLOB NOT NULL);
    -- One row: what this validator must not forget about its votes
    CREATE TABLE ballot (id INTEGER PRIMARY KEY CHECK (id = 0), data BLOB NOT NULL);
    CREATE TABLE transactions (
        id BLOB PRIMARY KEY,
        height INTEGER NOT NULL,
        position INTEGER NOT NULL,
        body BLOB NOT NULL,
        witness BLOB, -- NULL once pruned
        UNIQUE (height, position)
    ) WITHOUT ROWID;

    CREATE TABLE state_nodes (key BLOB PRIMARY KEY, node BLOB NOT NULL) WITHOUT ROWID;
    CREATE TABLE state_values (
        key BLOB NOT NULL,
        version INTEGER NOT NULL,
        value BLOB, -- NULL if deleted
        PRIMARY KEY (key, version)
    ) WITHOUT ROWID;

    -- What can be dropped once no version before `version` is needed
    CREATE TABLE stale_nodes (version INTEGER NOT NULL, key BLOB NOT NULL);
    CREATE INDEX stale_nodes_version ON stale_nodes (version);
    CREATE TABLE stale_values (
        version INTEGER NOT NULL, key BLOB NOT NULL, old_version INTEGER NOT NULL
    );
    CREATE INDEX stale_values_version ON stale_values (version);
";

/// Results of transactions, which older programs do not know. The version of the
/// schema stays the same, so that such a program still accepts the file if somebody
/// has to go back to it before the first contract exists.
const RESULTS_SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS outcomes (height INTEGER PRIMARY KEY, outcomes BLOB NOT NULL);
    -- Only finds the transactions, whose logs are in `outcomes`
    CREATE TABLE IF NOT EXISTS logs (
        height INTEGER NOT NULL,
        position INTEGER NOT NULL,
        address BLOB NOT NULL,
        topic BLOB NOT NULL, -- The first one, or empty
        PRIMARY KEY (height, position, address, topic)
    ) WITHOUT ROWID;
    -- Addresses and weights of elected validators
    CREATE TABLE IF NOT EXISTS electorates (root BLOB PRIMARY KEY, members BLOB NOT NULL)
        WITHOUT ROWID;
    -- Accounts that a block has touched, as they were afterwards. For explorers, since
    -- the state itself only knows hashes of addresses, and is soon dropped
    CREATE TABLE IF NOT EXISTS accounts (
        height INTEGER NOT NULL,
        address BLOB NOT NULL,
        account BLOB NOT NULL,
        PRIMARY KEY (height, address)
    ) WITHOUT ROWID;
    CREATE INDEX IF NOT EXISTS logs_address ON logs (address, height);
    CREATE INDEX IF NOT EXISTS logs_topic ON logs (topic, height);
";

/// Blocks and state in one SQLite file.
pub struct Store {
    db: Connection,
}

/// Where a transaction was included.
pub struct Included {
    pub height: u64,
    /// Place in the block.
    pub position: u64,
    pub body: TransactionBody,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        Self::prepare(db)
    }

    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(db: Connection) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        // Wait for the disk on every commit. A validator that forgets its last vote
        // after a power cut could vote for another block, which looks like fraud
        // and helps to split the network
        db.pragma_update(None, "synchronous", "FULL")?;
        match db.pragma_query_value(None, "user_version", |row| row.get(0))? {
            0i64 => db.execute_batch(&format!(
                "BEGIN; {SCHEMA} PRAGMA user_version = {SCHEMA_VERSION}; COMMIT;"
            ))?,
            version => ensure!(
                version == SCHEMA_VERSION,
                "the database has format {version}, but this program needs {SCHEMA_VERSION}"
            ),
        }
        db.execute_batch(&format!("BEGIN; {RESULTS_SCHEMA} COMMIT;"))?;
        Ok(Self { db })
    }

    pub fn height_of(&self, block: &Hash) -> Result<Option<u64>> {
        self.db
            .prepare_cached("SELECT height FROM blocks WHERE id = ?")?
            .query_row([block], |row| row.get::<_, i64>(0))
            .optional()?
            .map(|height| Ok(height.try_into()?))
            .transpose()
    }

    /// Accounts that a block has touched, as they were afterwards. Empty if the block
    /// was stored by an older program.
    pub fn touched_accounts(&self, height: u64) -> Result<Vec<(Address, Account)>> {
        let mut query = self.db.prepare_cached(
            "SELECT address, account FROM accounts WHERE height = ? ORDER BY address",
        )?;
        let rows = query.query_map([sql(height)?], |row| {
            Ok((row.get::<_, [u8; 20]>(0)?, row.get::<_, Vec<u8>>(1)?))
        })?;
        rows.map(|row| {
            let (address, account) = row?;
            Ok((Address::from_bytes(address), decode(&account)?))
        })
        .collect()
    }

    /// Height and place of up to `limit` transactions that have a log from one of
    /// `addresses` with one of `topics` in first place, oldest first. An empty list
    /// matches everything.
    pub fn transactions_with_logs(
        &self,
        heights: RangeInclusive<u64>,
        addresses: &[Address],
        topics: &[Hash],
        limit: usize,
    ) -> Result<Vec<(u64, u64)>> {
        let marks = |count: usize| vec!["?"; count].join(", ");
        let mut query =
            "SELECT DISTINCT height, position FROM logs WHERE height BETWEEN ? AND ?".to_owned();
        let mut values: Vec<Value> = vec![
            sql(*heights.start())?.into(),
            sql((*heights.end()).min(i64::MAX as u64))?.into(),
        ];
        if !addresses.is_empty() {
            query += &format!(" AND address IN ({})", marks(addresses.len()));
            let addresses = addresses.iter().map(|address| address.as_bytes().to_vec());
            values.extend(addresses.map(Value::from));
        }
        if !topics.is_empty() {
            query += &format!(" AND topic IN ({})", marks(topics.len()));
            values.extend(topics.iter().map(|topic| Value::from(topic.to_vec())));
        }
        query += " ORDER BY height, position LIMIT ?";
        values.push(sql(limit as u64)?.into());
        let mut query = self.db.prepare(&query)?;
        let rows = query.query_map(params_from_iter(values), |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?;
        rows.map(|row| {
            let (height, position) = row?;
            Ok((height.try_into()?, position.try_into()?))
        })
        .collect()
    }

    /// Transaction ids of a block, in order.
    pub fn transaction_ids(&self, height: u64) -> Result<Vec<Hash>> {
        let mut query = self
            .db
            .prepare_cached("SELECT id FROM transactions WHERE height = ? ORDER BY position")?;
        let ids = query.query_map([sql(height)?], |row| row.get(0))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    pub fn transaction(&self, id: &Hash) -> Result<Option<Included>> {
        self.db
            .prepare_cached("SELECT height, position, body FROM transactions WHERE id = ?")?
            .query_row([id], |row| {
                let height: i64 = row.get(0)?;
                Ok((height, row.get::<_, i64>(1)?, row.get::<_, Vec<u8>>(2)?))
            })
            .optional()?
            .map(|(height, position, body)| {
                Ok(Included {
                    height: height.try_into()?,
                    position: position.try_into()?,
                    body: decode(&body)?,
                })
            })
            .transpose()
    }

    /// Number of stored tree nodes and values, old versions included.
    pub fn state_size(&self) -> Result<(u64, u64)> {
        let count = |table: &str| -> Result<u64> {
            let query = format!("SELECT count(*) FROM {table}");
            let count: i64 = self.db.query_row(&query, [], |row| row.get(0))?;
            Ok(count.try_into()?)
        };
        Ok((count("state_nodes")?, count("state_values")?))
    }
}

impl Storage for Store {
    const KEPT_STATES: u64 = 1_000;

    fn header(&self, height: u64) -> Result<Option<Header>> {
        self.db
            .prepare_cached("SELECT header FROM blocks WHERE height = ?")?
            .query_row([sql(height)?], |row| row.get::<_, Vec<u8>>(0))
            .optional()?
            .map(|bytes| decode(&bytes))
            .transpose()
    }

    fn tip(&self) -> Result<Option<Header>> {
        self.db
            .prepare_cached("SELECT header FROM blocks ORDER BY height DESC LIMIT 1")?
            .query_row([], |row| row.get::<_, Vec<u8>>(0))
            .optional()?
            .map(|bytes| decode(&bytes))
            .transpose()
    }

    fn certificate(&self, height: u64) -> Result<Option<Certificate>> {
        self.db
            .prepare_cached("SELECT certificate FROM certificates WHERE height = ?")?
            .query_row([sql(height)?], |row| row.get::<_, Vec<u8>>(0))
            .optional()?
            .map(|bytes| decode(&bytes))
            .transpose()
    }

    fn signers(&self, height: u64) -> Result<Option<Vec<u16>>> {
        self.db
            .prepare_cached("SELECT signers FROM blocks WHERE height = ?")?
            .query_row([sql(height)?], |row| row.get::<_, Option<Vec<u8>>>(0))
            .optional()?
            .flatten()
            .map(|bytes| decode(&bytes))
            .transpose()
    }

    fn block(&self, height: u64) -> Result<Option<Block>> {
        // Everybody can build block 0, so nobody asks for it
        let Some(header) = self.header(height)?.filter(|_| height > 0) else {
            return Ok(None);
        };
        let mut query = self.db.prepare_cached(
            "SELECT body, witness FROM transactions WHERE height = ? ORDER BY position",
        )?;
        let rows = query.query_map([sql(height)?], |row| {
            Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Option<Vec<u8>>>(1)?))
        })?;
        let mut transactions = Vec::new();
        for row in rows {
            let (body, Some(witness)) = row? else {
                return Ok(None);
            };
            let (public_key, signature): (Option<PublicKey>, Signature) = decode(&witness)?;
            transactions.push(Transaction {
                body: decode(&body)?,
                public_key,
                signature,
            });
        }
        Ok(Some(Block {
            header,
            transactions,
        }))
    }

    fn first_block(&self) -> Result<u64> {
        Ok(1)
    }

    fn electorate(&self, root: &Hash) -> Result<Option<Vec<(Address, u64)>>> {
        self.db
            .prepare_cached("SELECT members FROM electorates WHERE root = ?")?
            .query_row([root], |row| row.get::<_, Vec<u8>>(0))
            .optional()?
            .map(|bytes| decode(&bytes))
            .transpose()
    }

    fn outcomes(&self, height: u64) -> Result<Option<Vec<Outcome>>> {
        self.db
            .prepare_cached("SELECT outcomes FROM outcomes WHERE height = ?")?
            .query_row([sql(height)?], |row| row.get::<_, Vec<u8>>(0))
            .optional()?
            .map(|bytes| decode(&bytes))
            .transpose()
    }

    fn append_genesis(&mut self, header: &Header, update: StateUpdate) -> Result<()> {
        let sql = self.db.transaction()?;
        insert_block(&sql, header, None)?;
        insert_state(&sql, update)?;
        Ok(sql.commit()?)
    }

    fn append(
        &mut self,
        block: &Block,
        certificate: Option<&Certificate>,
        result: BlockResult,
    ) -> Result<()> {
        let previous = self.tip()?;
        let tx = self.db.transaction()?;
        insert_block(&tx, &block.header, certificate)?;
        if let Some(previous) = previous.filter(|tip| !keeps_certificate(tip, &block.header)) {
            tx.prepare_cached("DELETE FROM certificates WHERE height = ?")?
                .execute([sql(previous.height)?])?;
        }
        if let Some(elected) = &result.elected {
            let members: Vec<_> = elected.members().collect();
            tx.prepare_cached("INSERT INTO electorates (root, members) VALUES (?, ?)")?
                .execute(params![elected.root(), borsh::to_vec(&members)?])?;
        }
        {
            let mut insert = tx.prepare_cached(
                "INSERT INTO transactions (id, height, position, body, witness)
                 VALUES (?, ?, ?, ?, ?)",
            )?;
            for (position, transaction) in block.transactions.iter().enumerate() {
                insert.execute(params![
                    transaction.body.id(),
                    sql(block.header.height)?,
                    sql(position as u64)?,
                    borsh::to_vec(&transaction.body)?,
                    borsh::to_vec(&(&transaction.public_key, &transaction.signature))?,
                ])?;
            }
        }
        insert_outcomes(&tx, block.header.height, &result.outcomes)?;
        insert_accounts(&tx, block.header.height, &result.accounts)?;
        insert_state(&tx, result.update)?;
        Ok(tx.commit()?)
    }

    fn prune_state(&mut self, oldest: u64) -> Result<()> {
        let oldest = sql(oldest)?;
        let tx = self.db.transaction()?;
        tx.execute(
            "DELETE FROM state_nodes
             WHERE key IN (SELECT key FROM stale_nodes WHERE version <= ?)",
            [oldest],
        )?;
        tx.execute(
            "DELETE FROM state_values WHERE (key, version) IN
             (SELECT key, old_version FROM stale_values WHERE version <= ?)",
            [oldest],
        )?;
        tx.execute("DELETE FROM stale_nodes WHERE version <= ?", [oldest])?;
        tx.execute("DELETE FROM stale_values WHERE version <= ?", [oldest])?;
        Ok(tx.commit()?)
    }

    fn ballot(&self) -> Result<Option<Vec<u8>>> {
        let mut query = self.db.prepare_cached("SELECT data FROM ballot")?;
        Ok(query.query_row([], |row| row.get(0)).optional()?)
    }

    fn save_ballot(&mut self, ballot: &[u8]) -> Result<()> {
        self.db
            .prepare_cached("INSERT OR REPLACE INTO ballot (id, data) VALUES (0, ?)")?
            .execute([ballot])?;
        Ok(())
    }
}

fn insert_block(
    tx: &SqlTransaction<'_>,
    header: &Header,
    certificate: Option<&Certificate>,
) -> Result<()> {
    let signers = certificate.map(|c| c.signers().collect::<Vec<u16>>());
    tx.prepare_cached("INSERT INTO blocks (height, id, header, signers) VALUES (?, ?, ?, ?)")?
        .execute(params![
            sql(header.height)?,
            header.id(),
            borsh::to_vec(header)?,
            signers.map(|signers| borsh::to_vec(&signers)).transpose()?,
        ])?;
    if let Some(certificate) = certificate {
        tx.prepare_cached("INSERT INTO certificates (height, certificate) VALUES (?, ?)")?
            .execute(params![sql(header.height)?, borsh::to_vec(certificate)?])?;
    }
    Ok(())
}

fn insert_outcomes(tx: &SqlTransaction<'_>, height: u64, outcomes: &[Outcome]) -> Result<()> {
    let height = sql(height)?;
    tx.prepare_cached("INSERT INTO outcomes (height, outcomes) VALUES (?, ?)")?
        .execute(params![height, borsh::to_vec(outcomes)?])?;
    let mut insert = tx.prepare_cached(
        "INSERT OR IGNORE INTO logs (height, position, address, topic) VALUES (?, ?, ?, ?)",
    )?;
    for (position, outcome) in outcomes.iter().enumerate() {
        for log in &outcome.receipt.logs {
            let topic = log.topics.first().map_or(&[][..], |topic| topic);
            let position = sql(position as u64)?;
            insert.execute(params![height, position, log.address.as_bytes(), topic])?;
        }
    }
    Ok(())
}

fn insert_accounts(
    tx: &SqlTransaction<'_>,
    height: u64,
    accounts: &[(Address, Account)],
) -> Result<()> {
    let height = sql(height)?;
    let mut insert =
        tx.prepare_cached("INSERT INTO accounts (height, address, account) VALUES (?, ?, ?)")?;
    for (address, account) in accounts {
        insert.execute(params![height, address.as_bytes(), borsh::to_vec(account)?])?;
    }
    Ok(())
}

fn insert_state(tx: &SqlTransaction<'_>, update: StateUpdate) -> Result<()> {
    let version = sql(update.version)?;
    let mut node = tx.prepare_cached("INSERT INTO state_nodes (key, node) VALUES (?, ?)")?;
    for (key, bytes) in update.nodes {
        node.execute(params![key, bytes])?;
    }
    let mut stale_node = tx.prepare_cached("INSERT INTO stale_nodes VALUES (?, ?)")?;
    for key in update.stale_nodes {
        stale_node.execute(params![version, key])?;
    }
    let mut previous = tx.prepare_cached(
        "INSERT INTO stale_values
         SELECT ?1, key, version FROM state_values
         WHERE key = ?2 AND version < ?1 ORDER BY version DESC LIMIT 1",
    )?;
    let mut value = tx.prepare_cached("INSERT INTO state_values VALUES (?, ?, ?)")?;
    let mut deletion = tx.prepare_cached("INSERT INTO stale_values VALUES (?1, ?2, ?1)")?;
    for (key, bytes) in update.values {
        previous.execute(params![version, key])?;
        value.execute(params![key, version, bytes])?;
        if bytes.is_none() {
            // The marker itself is useless once older values are gone
            deletion.execute(params![version, key])?;
        }
    }
    Ok(())
}

impl StateStore for Store {
    fn node(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self
            .db
            .prepare_cached("SELECT node FROM state_nodes WHERE key = ?")?
            .query_row([key], |row| row.get(0))
            .optional()?)
    }

    fn value(&self, key: &Hash, version: u64) -> Result<Option<Vec<u8>>> {
        let newest: Option<Option<Vec<u8>>> = self
            .db
            .prepare_cached(
                "SELECT value FROM state_values WHERE key = ? AND version <= ?
                 ORDER BY version DESC LIMIT 1",
            )?
            .query_row(params![key, sql(version)?], |row| row.get(0))
            .optional()?;
        Ok(newest.flatten())
    }
}

/// SQLite integers are signed.
fn sql(number: u64) -> Result<i64> {
    Ok(number.try_into()?)
}

fn decode<T: borsh::BorshDeserialize>(bytes: &[u8]) -> Result<T> {
    borsh::from_slice(bytes).context("the database is damaged")
}
