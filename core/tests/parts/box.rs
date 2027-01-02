//! `contracts/src/KisiBox.sol`: every number is compared with a second calculation, all of
//! its money is counted after every block, and people try to cheat.

use super::*;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const PRICES: [&str; 3] = ["1", "5", "25"];
const CALLBACK_GAS: u64 = 1_000_000;
const WORST: u128 = 16;
/// More than any random number costs here. What is too much comes back.
const SPARE: u128 = 50_000_000_000_000_000;

fn price(kind: u8) -> u128 {
    kisi(PRICES[usize::from(kind)]).units()
}

/// `contracts/mutate.ts` puts a broken contract into the folder `BOX`, to see whether
/// these tests notice.
fn artifact() -> Vec<u8> {
    let built = include_str!("../../../contracts/build/KisiBox.json").to_owned();
    let built = std::env::var("BOX").map_or(built, |path| {
        std::fs::read_to_string(format!("{path}/KisiBox.json")).unwrap()
    });
    let built: serde_json::Value = serde_json::from_str(&built).unwrap();
    unhex(built["bytecode"].as_str().unwrap().trim_start_matches("0x"))
}

/// What one kind of box remembers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Luck {
    misses: u128,
    pot: u128,
}

/// What the boxes of one opening hold: the rank of each, and the sum. Written from the
/// table in docs/BOX.md, not from the contract.
fn found(luck: &mut Luck, price: u128, number: &Hash, count: u128) -> (Vec<u8>, u128) {
    let mut ranks = Vec::new();
    let mut won = 0;
    for place in 0..count {
        luck.pot = (luck.pot + price / 25).min(price * 100);
        let drawn = keccak(&[&number[..], &word(place)].concat());
        // The remainder of a number with 256 bits
        let rest = |by: u128| {
            drawn
                .iter()
                .fold(0, |rest, b| (rest * 256 + u128::from(*b)) % by)
        };
        luck.misses += 1;
        let of_thousand = if luck.misses == 50 {
            940 + rest(60)
        } else {
            rest(1000)
        };
        let (rank, prize) = match of_thousand {
            0..550 => (0, price / 5),
            550..820 => (1, price / 5 * 4),
            820..940 => (2, price * 2),
            940..989 => (3, price * 4),
            989..999 => (4, price * 15),
            _ => (5, std::mem::take(&mut luck.pot)),
        };
        if rank >= 3 {
            luck.misses = 0;
        }
        ranks.push(rank);
        won += prize;
    }
    (ranks, won)
}

fn open(kind: u8, count: u8) -> Vec<u8> {
    call(
        "open(uint8,uint8)",
        &[word(kind.into()), word(count.into())],
    )
}

/// What the function `state` tells.
#[derive(Debug)]
struct State {
    sale: [bool; 3],
    pots: [u128; 3],
    bank: u128,
    request: u128,
    count: u128,
    misses: [u128; 3],
    owed: u128,
}

fn state(chain: &Chain, game: Address, player: Address) -> State {
    let out = chain.read(game, call("state(address)", &[address_word(player)]));
    assert_eq!(out.len(), 16 * 32);
    let part = |i: usize| number(&out[32 * i..32 * i + 32]);
    State {
        sale: [0, 1, 2].map(|i| part(i) == 1),
        pots: [3, 4, 5].map(part),
        bank: part(6),
        request: part(8),
        count: part(10),
        misses: [11, 12, 13].map(part),
        owed: part(15),
    }
}

fn value_of(chain: &Chain, game: Address, name: &str) -> u128 {
    number(&chain.read(game, call(name, &[])))
}

/// Everything in the contract belongs to exactly one of the four parts. `owed` is the sum of
/// what these tests know about.
fn count_game(chain: &Chain, game: Address, owed: u128) {
    let now = state(chain, game, address(USER));
    let parts = now.pots.iter().sum::<u128>()
        + now.bank
        + value_of(chain, game, "reserved()")
        + value_of(chain, game, "owedToAll()");
    assert_eq!(parts, chain.balance(game));
    assert_eq!(value_of(chain, game, "owedToAll()"), owed);
}

/// The only event with this name that the game has made, without its name: first what can be
/// searched, then the rest.
fn told(outcome: &Outcome, game: Address, event: &str) -> Vec<Hash> {
    let name = keccak(event.as_bytes());
    let logs = outcome.receipt.logs.iter();
    let own: Vec<_> = logs
        .filter(|log| log.address == game && log.topics[0] == name)
        .collect();
    assert_eq!(own.len(), 1, "{event}");
    let data = own[0].data.chunks(32).map(|part| part.try_into().unwrap());
    own[0].topics[1..].iter().copied().chain(data).collect()
}

/// A game of `USER`, with this much money in the bank and everything for sale.
fn game_in(chain: &mut Chain, bank: &str) -> Address {
    let create = Action::Create {
        value: kisi(bank),
        init_code: artifact(),
    };
    let tx = chain.sign(USER, chain.nonce(USER), 15_000_000, create);
    let game = chain.add(vec![tx]).1.outcomes.pop().unwrap();
    let owner = told(&game, game.created.unwrap(), "OwnerChanged(address)");
    assert_eq!(owner, [address_word(address(USER))]);
    let game = game.created.unwrap();
    for kind in 0..3 {
        let input = call("setForSale(uint8,bool)", &[word(kind), word(1)]);
        let done = chain.ok(USER, game, 0, input);
        let sale = told(&done, game, "ForSale(uint8,bool)");
        assert_eq!(sale, [word(kind), word(1)]);
    }
    game
}

/// The first event of another contract.
fn logs_of_outcome(outcome: &Outcome, contract: Address) -> &Log {
    let mut logs = outcome.receipt.logs.iter();
    logs.find(|log| log.address == contract).unwrap()
}

fn refused(outcome: &Outcome, error: &str) {
    assert!(!outcome.receipt.success, "{error} was expected");
    assert_eq!(outcome.output, call(error, &[]), "instead of {error}");
}

/// Two different validators, so that what waits is answered.
fn answer(chain: &mut Chain, game: Address) -> Vec<(Address, Vec<u8>, u128)> {
    let mut all = Vec::new();
    for builder in [0, 1, 2] {
        let (_, result) = chain.add_by(builder, vec![]);
        for log in logs_of(&result, KISI_VRF, FULFILLED) {
            assert_eq!(number(&log.data[64..96]), 1, "a callback failed");
        }
        all.extend(finds(&result, game));
        let owed = value_of(chain, game, "owedToAll()");
        count_game(chain, game, owed);
    }
    all
}

/// Player, ranks and sum of each event `Found`.
fn finds(result: &BlockResult, game: Address) -> Vec<(Address, Vec<u8>, u128)> {
    let opened = logs_of(
        result,
        game,
        "Opened(address,uint256,uint8,uint8,uint8,uint80,uint256)",
    );
    let found = logs_of(result, game, "Found(address,uint256,uint40,uint256)");
    assert_eq!(opened.len(), found.len());
    let one = |(opened, found): (&&Log, &&Log)| {
        assert_eq!(opened.topics[1..], found.topics[1..]);
        let player = Address::from_bytes(found.topics[1][12..].try_into().unwrap());
        // Whoever reads the events gets to the same result as the contract
        let part = |i: usize| number(&opened.data[32 * i..32 * i + 32]);
        let mut luck = Luck {
            misses: part(2),
            pot: part(3),
        };
        let drawn = opened.data[128..160].try_into().unwrap();
        let (ranks, won) = self::found(&mut luck, price(part(0) as u8), &drawn, part(1));
        let packed = number(&found.data[..32]);
        let told: Vec<u8> = (0..ranks.len())
            .map(|i| (packed >> (4 * i)) as u8 & 15)
            .collect();
        assert_eq!(told, ranks);
        assert_eq!(packed >> (4 * ranks.len()), 0);
        assert_eq!(number(&found.data[32..64]), won);
        (player, ranks, won)
    };
    opened.iter().zip(&found).map(one).collect()
}

/// A contract that plays: what comes with data goes on to the game. When it gets money, it
/// does `behaviour`.
fn puppet(game: Address, behaviour: &[u8]) -> Vec<u8> {
    let mut code = vec![0x36, 0x15, 0x60, 0, 0x57];
    code.extend([0x36, 0x5f, 0x5f, 0x37, 0x5f, 0x5f, 0x36, 0x5f, 0x34, 0x73]);
    code.extend(game.as_bytes());
    code.extend([0x5a, 0xf1, 0x3d, 0x5f, 0x5f, 0x3e, 0x60, 0, 0x57]);
    code.extend([0x3d, 0x5f, 0xfd]);
    let works = code.len();
    code.extend([0x5b, 0x3d, 0x5f, 0xf3]);
    code[works - 5] = works as u8;
    code[3] = code.len() as u8;
    code.push(0x5b);
    code.extend(behaviour);
    code
}

/// Code in place of KisiVrf with random numbers that we choose. It passes the long call with
/// a number on to the game, and answers everything else with 7, as the price and as the id.
fn chosen_numbers(game: Address) -> Override {
    let mut code = vec![0x36, 0x60, 120, 0x10, 0x60, 13, 0x57];
    code.extend([0x60, 7, 0x5f, 0x52, 0x60, 32]);
    // The jump target has to come after this answer
    code[5] = code.len() as u8 + 2;
    code.extend([0x5f, 0xf3, 0x5b]);
    code.extend([0x36, 0x5f, 0x5f, 0x37, 0x5f, 0x5f, 0x36, 0x5f, 0x5f, 0x73]);
    code.extend(game.as_bytes());
    code.push(0x62);
    code.extend(&CALLBACK_GAS.to_be_bytes()[5..]);
    code.extend([0xf1, 0x60, 0, 0x57, 0x5f, 0x5f, 0xfd]);
    let works = code.len() as u8;
    code.extend([0x5b, 0x00]);
    let jump = code.len() - 8;
    code[jump + 1] = works;
    Override {
        code: Some(code),
        ..Override::default()
    }
}

/// The sandbox goes on with its own state, so that thousands of openings take no blocks.
#[test]
fn every_box_holds_what_the_table_says() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::new();
    let game = game_in(&mut chain, "500000");
    let slot = chain.tip.slot + 1;
    let mut sandbox = Sandbox::new(&chain.spec, &chain.tip, &chain.store, slot).unwrap();
    sandbox.change(KISI_VRF, &chosen_numbers(game)).unwrap();
    let player = address(USER + 1);
    let mut run = |to: Address, value: u128, input: Vec<u8>| {
        let simulation = Simulation {
            sender: player,
            to: Some(to),
            value: Amount::from_units(value),
            input,
            steps: vec![],
            gas_limit: 5_000_000,
            encoded_len: 0,
        };
        let outcome = sandbox.run(&simulation, None).unwrap();
        assert!(outcome.receipt.success, "{:?}", outcome.output);
        outcome
    };
    let mut luck = [Luck::default(); 3];
    let mut dice = Dice(7);
    let (mut boxes, mut sure, mut full, mut ranks_seen) = (0, 0, 0, [0; 6]);
    for _ in 0..6_000 {
        let kind = dice.roll(3) as u8;
        let count = 1 + dice.roll(10) as u8;
        let own = &mut luck[usize::from(kind)];
        run(game, price(kind) * u128::from(count) + 7, open(kind, count));
        let drawn = keccak(&dice.roll(u64::MAX).to_be_bytes());
        let arguments = [word(7), word(64), word(1), drawn];
        let input = call("rawFulfillRandomWords(uint256,uint256[])", &arguments);
        let outcome = run(KISI_VRF, 0, input);
        sure += u32::from(own.misses + u128::from(count) >= 50);
        let (ranks, won) = found(own, price(kind), &drawn, count.into());
        full += u32::from(own.pot == price(kind) * 100);
        let log = &outcome.receipt.logs[1];
        let packed = ranks
            .iter()
            .rev()
            .fold(0, |all, rank| all << 4 | u128::from(*rank));
        assert_eq!(number(&log.data[..32]), packed);
        assert_eq!(number(&log.data[32..64]), won);
        boxes += u32::from(count);
        ranks.iter().for_each(|r| ranks_seen[usize::from(*r)] += 1);
    }
    assert!(
        boxes > 30_000 && sure > 40 && full > 5,
        "{boxes} {sure} {full}"
    );
    assert!(ranks_seen.iter().all(|seen| *seen > 5), "{ranks_seen:?}");
    let out = run(game, 0, call("state(address)", &[address_word(player)]));
    for (i, own) in luck.iter().enumerate() {
        assert_eq!(number(&out.output[32 * (3 + i)..32 * (4 + i)]), own.pot);
        assert_eq!(
            number(&out.output[32 * (11 + i)..32 * (12 + i)]),
            own.misses
        );
    }
}

/// The promises of docs/BOX.md. The contract does the same, as the test above shows.
#[test]
fn the_odds_are_the_ones_that_people_read() {
    if !is_revised() {
        return;
    }
    let mut luck = Luck::default();
    let mut seen = [0_u32; 6];
    let (mut won, mut plain) = (0, 0);
    let count = 2_000_000_u32;
    for place in 0..count / 10 {
        let drawn = keccak(&place.to_be_bytes());
        let (ranks, sum) = found(&mut luck, 1_000, &drawn, 10);
        won += sum;
        for rank in ranks {
            seen[usize::from(rank)] += 1;
            plain += [200, 800, 2_000, 4_000, 15_000, 0][usize::from(rank)];
        }
    }
    let share = |n: u32| f64::from(n) / f64::from(count);
    // With the promise after 49 boxes, which makes the good ones a little more likely
    for (rank, wanted) in [0.5483, 0.2692, 0.1196, 0.0513, 0.0105, 0.0010]
        .iter()
        .enumerate()
    {
        let difference = (share(seen[rank]) - wanted).abs();
        assert!(
            difference < 0.0015,
            "{rank}: {} {wanted}",
            share(seen[rank])
        );
    }
    let back = won as f64 / (f64::from(count) * 1_000.0);
    assert!((0.955..0.975).contains(&back), "{back}");
    let without_pots = plain as f64 / (f64::from(count) * 1_000.0);
    assert!((0.918..0.935).contains(&without_pots), "{without_pots}");
}

#[test]
fn people_play_with_real_numbers() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::elected();
    let game = game_in(&mut chain, "10000");
    let player = USER + 1;
    let before = chain.balance(address(player));
    let fee = value_of(&chain, game, "fee()");
    let paid = chain.ok(player, game, price(1) * 10 + SPARE, open(1, 10));
    count_game(&chain, game, 0);
    let opening = told(&paid, game, "Opening(address,uint256,uint8,uint8)");
    let asked = logs_of_outcome(&paid, KISI_VRF);
    // The price of the number, and that it takes two different validators
    assert_eq!(number(&asked.data[64..96]), 2);
    assert_eq!(number(&asked.data[96..128]), fee);
    assert_eq!(opening[0], address_word(address(player)));
    assert_eq!(opening[1], asked.topics[1]);
    assert_eq!(opening[2..], [word(1), word(10)]);
    let cost = paid.receipt.gas_used as u128 * chain.tip.base_fee.units();
    // What was too much came back in the same transaction
    assert_eq!(
        before - chain.balance(address(player)),
        price(1) * 10 + fee + cost
    );
    let waiting = state(&chain, game, address(player));
    assert!(waiting.request != 0 && waiting.count == 10);
    assert_eq!(value_of(&chain, game, "reserved()"), price(1) * 10 * WORST);
    let before = chain.balance(address(player));
    let all = answer(&mut chain, game);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].0, address(player));
    // The prize is there without another transaction
    assert_eq!(chain.balance(address(player)), before + all[0].2);
    let now = state(&chain, game, address(player));
    assert_eq!((now.request, now.owed), (0, 0));
    assert_eq!(value_of(&chain, game, "reserved()"), 0);
    assert_eq!(now.misses[0], 0);
    assert_eq!(now.misses[2], 0);
}

#[test]
fn everything_else_is_refused() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::elected();
    // Just enough for ten of the second box, and not for more
    let game = game_in(&mut chain, "750");
    let player = USER + 1;
    let fee = value_of(&chain, game, "fee()");
    refused(
        &chain.run_tx(player, game, SPARE, open(3, 1)),
        "NoSuchBox()",
    );
    refused(&chain.run_tx(player, game, SPARE, open(0, 0)), "BadCount()");
    let much = kisi("1000").units();
    refused(&chain.run_tx(player, game, much, open(0, 11)), "BadCount()");
    refused(
        &chain.run_tx(player, game, much, open(2, 3)),
        "BankTooSmall()",
    );
    let low = chain.run_tx(player, game, price(1) * 10 + fee - 1, open(1, 10));
    assert!(!low.receipt.success);
    assert_eq!(
        low.output,
        call("PaidTooLittle(uint256)", &[word(price(1) * 10 + fee)])
    );
    let take = |to: u32, amount| {
        call(
            "withdraw(address,uint256)",
            &[address_word(address(to)), word(amount)],
        )
    };
    let recover = call("recover(address)", &[address_word(address(player))]);
    // All by one validator, so that there is no answer yet
    let buy = chain.invoke(player, game, price(1) * 10 + fee, open(1, 10));
    let (_, result) = chain.add_by(1, vec![buy]);
    assert!(result.outcomes.last().unwrap().receipt.success);
    assert_eq!(state(&chain, game, address(player)).bank, 0);
    for (who, value, input, error) in [
        (player, much, open(0, 1), "StillWaiting()"),
        (player + 1, much, open(0, 1), "BankTooSmall()"),
        // What waiting boxes could win belongs to nobody yet, also not to the owner
        (USER, 0, take(USER, 1), "BankTooSmall()"),
        (USER, 0, recover.clone(), "StillWaiting()"),
    ] {
        let tx = chain.invoke(who, game, value, input);
        let (_, result) = chain.add_by(1, vec![tx]);
        refused(result.outcomes.last().unwrap(), error);
    }

    // Stopping the sale does not stop boxes that are paid for
    let sale = |kind: u128, on: u128| call("setForSale(uint8,bool)", &[word(kind), word(on)]);
    chain.ok(USER, game, 0, sale(0, 0));
    assert_eq!(
        state(&chain, game, address(player)).sale,
        [false, true, true]
    );
    // Somebody else pretends to be the network
    let fake = [word(7), word(64), word(1), word(1)];
    let fake = call("rawFulfillRandomWords(uint256,uint256[])", &fake);
    refused(&chain.run_tx(player, game, 0, fake), "OnlyVrf()");
    answer(&mut chain, game);
    assert_eq!(state(&chain, game, address(player)).request, 0);
    refused(
        &chain.run_tx(player, game, much, open(0, 1)),
        "NotForSale()",
    );
    refused(&chain.run_tx(USER, game, 0, recover), "NothingToRecover()");
    let claim = call("claim(address)", &[address_word(address(player))]);
    refused(&chain.run_tx(player, game, 0, claim), "NothingToClaim()");

    // Only the owner, and only until somebody else has accepted
    let offer = call("offerOwnership(address)", &[address_word(address(player))]);
    let accept = call("acceptOwnership()", &[]);
    for input in [sale(0, 1), take(player, 0), offer.clone()] {
        refused(&chain.run_tx(player, game, 0, input), "NotOwner()");
    }
    refused(&chain.run_tx(USER, game, 0, sale(3, 1)), "NoSuchBox()");
    refused(&chain.run_tx(player, game, 0, accept.clone()), "NotOwner()");
    chain.ok(USER, game, 0, offer);
    chain.ok(USER, game, 0, sale(0, 1));
    let accepted = chain.ok(player, game, 0, accept.clone());
    let owner = told(&accepted, game, "OwnerChanged(address)");
    assert_eq!(owner, [address_word(address(player))]);
    assert_eq!(value_of(&chain, game, "nextOwner()"), 0);
    refused(&chain.run_tx(player, game, 0, accept), "NotOwner()");
    refused(&chain.run_tx(USER, game, 0, sale(0, 0)), "NotOwner()");

    // The bank, to the last unit, and the pots stay
    let now = state(&chain, game, address(player));
    assert!(now.pots[1] > 0 && now.pots[1] <= price(1) * 4 / 10);
    refused(
        &chain.run_tx(player, game, 0, take(USER + 3, now.bank + 1)),
        "BankTooSmall()",
    );
    let before = chain.balance(address(USER + 3));
    let taken = chain.ok(player, game, 0, take(USER + 3, now.bank));
    let taken = told(&taken, game, "Withdrawn(address,uint256)");
    assert_eq!(taken, [address_word(address(USER + 3)), word(now.bank)]);
    assert_eq!(chain.balance(address(USER + 3)), before + now.bank);
    assert_eq!(chain.balance(game), now.pots.iter().sum::<u128>());
    count_game(&chain, game, 0);
}

/// Ten boxes of a contract that uses all gas that it gets, and then refuses the money.
#[test]
fn the_callback_has_enough_gas() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::elected();
    let game = game_in(&mut chain, "10000");
    let greedy = chain.deploy(&puppet(game, BURN));
    let fee = value_of(&chain, game, "fee()");
    assert_eq!(fee, (u128::from(CALLBACK_GAS) + 801_000) * chain.base_fee());
    chain.ok(USER + 1, greedy, price(0) * 10 + fee, open(0, 10));
    let id = state(&chain, game, greedy).request;
    let mut most = 0;
    for seed in 0..40 {
        let arguments = [word(id), word(64), word(1), keccak(&[seed])];
        let input = call("rawFulfillRandomWords(uint256,uint256[])", &arguments);
        let slot = chain.tip.slot + 1;
        let mut sandbox = Sandbox::new(&chain.spec, &chain.tip, &chain.store, slot).unwrap();
        sandbox.change(KISI_VRF, &chosen_numbers(game)).unwrap();
        let simulation = Simulation {
            sender: address(USER),
            to: Some(KISI_VRF),
            value: Amount::ZERO,
            input,
            steps: vec![],
            gas_limit: 5_000_000,
            encoded_len: 0,
        };
        let outcome = sandbox.run(&simulation, None).unwrap();
        println!(
            "{} {}",
            outcome.receipt.success,
            outcome.receipt.gas_used - 21_000
        );
        assert!(outcome.receipt.success, "{:?}", outcome.output);
        most = most.max(outcome.receipt.gas_used - 21_000);
        let found = told(&outcome, game, "Found(address,uint256,uint40,uint256)");
        let kept = told(&outcome, game, "Kept(address,uint256)");
        assert_eq!(kept, [address_word(greedy), found[3]]);
        // Neither a second answer nor one to a question of nobody does anything
        for id in [id, id + 1] {
            let arguments = [word(id), word(64), word(1), word(5)];
            let input = call("rawFulfillRandomWords(uint256,uint256[])", &arguments);
            let again = Simulation {
                input,
                ..simulation.clone()
            };
            let again = sandbox.run(&again, None).unwrap();
            assert!(again.receipt.success && again.receipt.logs.is_empty());
        }
    }
    // The promised bound has room for a fifth more
    assert!(most * 6 / 5 <= CALLBACK_GAS, "{most}");
    let all = answer(&mut chain, game);
    let won = all[0].2;
    assert_eq!(state(&chain, game, greedy).owed, won);
    assert_eq!(chain.balance(greedy), 0);
    // It can name somebody who takes the money, once
    let claim = |to| call("claim(address)", &[address_word(to)]);
    refused(
        &chain.run_tx(USER + 1, greedy, 0, claim(greedy)),
        "PaymentRefused()",
    );
    let before = chain.balance(address(USER + 2));
    chain.ok(USER + 1, greedy, 0, claim(address(USER + 2)));
    assert_eq!(chain.balance(address(USER + 2)), before + won);
    refused(
        &chain.run_tx(USER + 1, greedy, 0, claim(address(USER + 2))),
        "NothingToClaim()",
    );
    count_game(&chain, game, 0);
    // Change that is not taken stops the whole purchase, also the smallest
    let fee = value_of(&chain, game, "fee()");
    let one = chain.run_tx(USER + 1, greedy, price(0) + fee + 1, open(0, 1));
    refused(&one, "PaymentRefused()");
    refused(
        &chain.run_tx(USER + 1, greedy, price(0) + SPARE, open(0, 1)),
        "PaymentRefused()",
    );
}

/// A contract that calls back while it is paid gets nothing more.
#[test]
fn nobody_is_paid_twice() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::elected();
    let game = game_in(&mut chain, "10000");
    // claim(this), whenever money comes
    let mut again = vec![0x63];
    again.extend(selector("claim(address)"));
    again.extend([0x60, 224, 0x1b, 0x5f, 0x52, 0x30, 0x60, 4, 0x52]);
    again.extend([0x5f, 0x5f, 0x60, 36, 0x5f, 0x5f, 0x73]);
    again.extend(game.as_bytes());
    again.extend([0x5a, 0xf1, 0x00]);
    let thief = chain.deploy(&puppet(game, &again));
    let fee = value_of(&chain, game, "fee()");
    for _ in 0..3 {
        chain.ok(USER + 1, thief, price(0) * 2 + fee, open(0, 2));
        let before = chain.balance(thief);
        let won = answer(&mut chain, game)[0].2;
        let now = state(&chain, game, thief);
        assert_eq!(chain.balance(thief) - before + now.owed, won);
        let owed = now.owed;
        let before = chain.balance(thief);
        let claim = call("claim(address)", &[address_word(thief)]);
        let done = chain.run_tx(USER + 1, thief, 0, claim).receipt.success;
        assert_eq!(done, owed > 0);
        assert_eq!(chain.balance(thief), before + owed);
        count_game(&chain, game, now.owed - owed);
    }
}

#[test]
fn boxes_without_an_answer_are_paid_back() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::elected();
    let game = game_in(&mut chain, "10000");
    let players = [USER + 1, USER + 2];
    let fee = value_of(&chain, game, "fee()");
    for player in players {
        let tx = chain.invoke(player, game, price(2) * 3 + SPARE, open(2, 3));
        chain.add_by(1, vec![tx]);
    }
    let (start, bank) = (chain.tip.height, state(&chain, game, address(USER)).bank);
    let recover = |player| call("recover(address)", &[address_word(address(player))]);
    // Only one validator builds, so nothing is ever decided
    while chain.tip.height < start + 250 {
        chain.add_by(1, vec![]);
    }
    let early = chain.invoke(USER, game, 0, recover(players[0]));
    let (_, result) = chain.add_by(1, vec![early]);
    refused(result.outcomes.last().unwrap(), "StillWaiting()");
    while chain.waiting() > 0 {
        chain.add_by(1, vec![]);
    }
    // Until then nobody can buy a second time
    let again = chain.run_tx(players[0], game, price(0) + SPARE, open(0, 1));
    refused(&again, "StillWaiting()");
    for player in players {
        let before = chain.balance(address(player));
        let id = state(&chain, game, address(player)).request;
        let done = chain.ok(USER, game, 0, recover(player));
        let told = told(&done, game, "Recovered(address,uint256,uint256)");
        let amount = word(price(2) * 3 + fee);
        assert_eq!(told, [address_word(address(player)), word(id), amount]);
        assert_eq!(chain.balance(address(player)), before + price(2) * 3 + fee);
        refused(
            &chain.run_tx(USER, game, 0, recover(player)),
            "NothingToRecover()",
        );
        count_game(&chain, game, 0);
    }
    let now = state(&chain, game, address(USER));
    assert_eq!(now.bank, bank + 2 * price(2) * 3 * (WORST - 1));
    assert_eq!((now.pots, chain.balance(KISI_VRF)), ([0; 3], 0));
}

/// Many players at the same time, in a random order, also some whose money cannot be sent.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_random_mix_of_players_gets_exactly_what_the_numbers_say() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::elected();
    let game = game_in(&mut chain, "20000");
    let refusing = chain.deploy(&puppet(game, FAIL));
    let mut dice = Dice(99);
    let mut luck: BTreeMap<(Address, u8), u128> = BTreeMap::new();
    let mut pots = [0; 3];
    let mut waiting: BTreeMap<Address, (u8, u8)> = BTreeMap::new();
    let mut owed = 0;
    let (mut openings, mut boxes) = (0, 0);
    for _ in 0..250 {
        let mut txs = Vec::new();
        for player in USER + 1..USER + 9 {
            let who = if player == USER + 8 {
                refusing
            } else {
                address(player)
            };
            if waiting.contains_key(&who) || dice.roll(3) > 0 {
                continue;
            }
            let (kind, count) = (dice.roll(3) as u8, 1 + dice.roll(10) as u8);
            let fee = value_of(&chain, game, "fee()");
            let value = price(kind) * u128::from(count) + fee;
            let to = if who == refusing { refusing } else { game };
            txs.push(chain.invoke(player, to, value, open(kind, count)));
            waiting.insert(who, (kind, count));
        }
        if dice.roll(6) == 0 {
            let bank = state(&chain, game, address(USER)).bank;
            let amount = bank / 50;
            let input = [address_word(address(USER)), word(amount)];
            let input = call("withdraw(address,uint256)", &input);
            txs.push(chain.invoke(USER, game, 0, input));
        }
        let builder = dice.roll(4) as u32;
        let (_, result) = chain.add_by(builder, txs);
        for (player, ranks, won) in finds(&result, game) {
            let (kind, count) = waiting.remove(&player).unwrap();
            assert_eq!(ranks.len(), usize::from(count));
            let pot = &mut pots[usize::from(kind)];
            let misses = luck.entry((player, kind)).or_default();
            // The events were checked against the numbers, so only what lasts is left
            for rank in &ranks {
                *pot = (*pot + price(kind) / 25).min(price(kind) * 100);
                *misses = if *rank > 2 { 0 } else { *misses + 1 };
                *pot = if *rank == 5 { 0 } else { *pot };
            }
            owed += if player == refusing { won } else { 0 };
            openings += 1;
            boxes += ranks.len();
        }
        count_game(&chain, game, owed);
        let now = state(&chain, game, refusing);
        assert_eq!((now.pots, now.owed), (pots, owed));
        let reserved = waiting
            .values()
            .map(|(k, c)| price(*k) * u128::from(*c) * WORST);
        assert_eq!(value_of(&chain, game, "reserved()"), reserved.sum());
    }
    for ((player, kind), misses) in luck {
        let now = state(&chain, game, player).misses[usize::from(kind)];
        assert_eq!(now, misses);
    }
    assert!(openings > 150 && boxes > 800, "{openings} {boxes}");
}
