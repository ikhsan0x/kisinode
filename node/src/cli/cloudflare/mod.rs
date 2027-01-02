//! `kisinode dashboard connect` and `disconnect`: the dashboard under a name of the
//! operator, through a Cloudflare Tunnel and behind Cloudflare Access.
//!
//! The order matters: the login of Access comes before the tunnel, and the DNS
//! record comes last, so that the name is never open without a guard.

mod api;
mod system;
#[cfg(test)]
mod tests;

use std::{
    fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use kisi_chain::hex;
use kisinode::{dashboard, random};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use api::{Api, App, Record, Tunnel};
pub use system::{Paths, Server, System};

/// Where the data of the node is, as the installer sets it up.
pub const DATA: &str = "/var/lib/kisinode/data";

const SERVICE: &str = "kisinode-tunnel.service";
const NODE_SERVICE: &str = "kisinode.service";
const NOTE: &str = "cloudflare.json";
const TOKEN: &str = "tunnel-token";
const PROGRAM: &str = "cloudflared";
/// A longer file holds no name of a host.
const MAX_HOST_FILE: u64 = 300;
/// How many seconds the tunnel gets to connect.
const PATIENCE: u32 = 60;
const DASHBOARD: &str = "http://127.0.0.1:5476";
const TOKENS_PAGE: &str = "https://dash.cloudflare.com/profile/api-tokens";

/// The release of cloudflared that is installed, and what its file must hash to.
/// Raise all of them together, from
/// <https://github.com/cloudflare/cloudflared/releases>.
const VERSION: &str = "2026.12.2";
const SHA256_X86_64: &str = "758796d8fdea3c095a6899865e50a7a80b99d12d63a6e0e881ac14dcb1da51c2";
const SHA256_AARCH64: &str = "4dcab96c353485a9b7f3919c2762f2875560553469460c821a696b6f16e2d947";

/// What the token needs: the key in the link, what it is called, and why.
/// The keys are from
/// <https://developers.cloudflare.com/fundamentals/api/how-to/account-owned-token-template/>.
const PERMISSIONS: [(&str, &str, &str); 5] = [
    ("argotunnel", "edit", "Account > Cloudflare Tunnel > Edit"),
    (
        "access",
        "edit",
        "Account > Access: Apps and Policies > Edit",
    ),
    // Accounts made since June 2026 do not have the one-time PIN yet
    (
        "access_acct",
        "edit",
        "Account > Access: Organizations, Identity Providers, and Groups > Edit (Read is enough if the One-time PIN login exists already)",
    ),
    ("dns", "edit", "Zone > DNS > Edit"),
    ("zone", "read", "Zone > Zone > Read"),
];

/// Where cloudflared comes from.
pub struct Release {
    pub url: String,
    pub sha256: &'static str,
}

impl Release {
    fn pinned() -> Result<Self> {
        let (arch, sha256) = match std::env::consts::ARCH {
            "x86_64" => ("amd64", SHA256_X86_64),
            "aarch64" => ("arm64", SHA256_AARCH64),
            other => bail!("there is no cloudflared here for the processor {other}"),
        };
        let base = "https://github.com/cloudflare/cloudflared/releases/download";
        Ok(Self {
            url: format!("{base}/{VERSION}/cloudflared-linux-{arch}"),
            sha256,
        })
    }
}

/// What was made, so that it can be removed again. Never holds a token.
#[derive(Serialize, Deserialize, Clone, Default)]
struct Note {
    name: String,
    dir: PathBuf,
    account: String,
    zone: String,
    /// The public name the dashboard had before, if it had another one.
    #[serde(default)]
    previous_host: Option<String>,
    /// Only if this command added the one-time PIN login.
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    app: Option<String>,
    #[serde(default)]
    tunnel: Option<String>,
    #[serde(default)]
    record: Option<String>,
}

impl Note {
    fn app_name(&self) -> String {
        format!("Kisinode dashboard {}", self.name)
    }

    fn tunnel_name(&self) -> String {
        format!("kisinode {}", self.name)
    }
}

/// Something that the run in progress is about to make. It is listed before it is
/// asked for, because the answer can get lost although the thing was made.
#[derive(Clone, Copy, PartialEq)]
enum Made {
    Provider,
    App,
    Tunnel,
    Host,
    Program,
    Token,
    Service,
    Record,
}

pub struct Setup<'a> {
    pub system: &'a mut dyn System,
    pub paths: Paths,
    /// Where Cloudflare's API is.
    pub api: String,
    pub release: Release,
}

impl<'a> Setup<'a> {
    pub fn server(system: &'a mut dyn System) -> Result<Self> {
        let api = std::env::var("KISINODE_CLOUDFLARE_API").unwrap_or_else(|_| api::BASE.into());
        api::check_base(&api)?;
        Ok(Self {
            system,
            paths: Paths::default(),
            api,
            release: Release::pinned()?,
        })
    }

    pub fn connect(&mut self, name: &str, dir: &Path) -> Result<()> {
        let name = host_name(name)?;
        self.system.check()?;
        ensure!(dir.is_dir(), "there is no folder {}", dir.display());
        self.system
            .systemctl(&["is-active", "--quiet", NODE_SERVICE])
            .context("the node is not running as a service. Install it first")?;
        let before = self.read_note()?;
        if let Some(note) = &before {
            ensure!(
                note.name == name,
                "this server is connected to {}. First run: sudo kisinode dashboard disconnect",
                note.name
            );
        }

        self.explain_token(&name);
        let api = self.api()?;
        let emails = self
            .system
            .ask("Email address(es) that may log in: ", false)?;
        let emails = email_list(&emails)?;

        // Everything is only looked at first, so that a refusal leaves nothing
        let zone = find_zone(&api, &name)?;
        let account = zone.account.id.clone();
        let mut note = before.clone().unwrap_or_else(|| Note {
            name: name.clone(),
            dir: dir.to_owned(),
            account: account.clone(),
            zone: zone.id.clone(),
            ..Note::default()
        });
        ensure!(
            note.account == account && note.zone == zone.id,
            "{name} has moved to another zone or account. First run: sudo kisinode dashboard disconnect"
        );
        note.dir = dir.to_owned();
        let ours = before.is_some();

        let records = api.records(&zone.id, &name)?;
        ensure!(
            records.iter().all(|r| ours && is_our_record(r, &note)),
            "{name} has a DNS record already, which this command did not make. Remove it or choose another name. Nothing was changed"
        );
        let team = api.team(&account)?.with_context(|| {
            "Zero Trust is not set up in this Cloudflare account. Open https://one.dash.cloudflare.com/, \
             choose a team name and a plan (Free is enough), then run this command again. Nothing was changed"
        })?;
        let providers = api.providers(&account)?;
        let pin = providers
            .iter()
            .find(|p| p.kind == "onetimepin")
            .map(|p| p.id.clone());
        let app = find_app(&api, &note)?;
        ensure!(
            ours || app.is_none() && api.apps(&account, &name)?.is_empty(),
            "Cloudflare Access protects {name} already, with an application this command did not make. Remove it or choose another name. Nothing was changed"
        );
        let tunnel = find_tunnel(&api, &note)?;
        ensure!(
            ours || tunnel.is_none(),
            "there is a tunnel named \"{}\" already. Delete it at https://one.dash.cloudflare.com/ or choose another name. Nothing was changed",
            note.tunnel_name()
        );

        if note.previous_host.is_none() {
            note.previous_host = read_host(dir).filter(|host| *host != name);
        }
        self.write_note(&note)?;

        let mut made = Vec::new();
        let found = Found {
            team,
            pin,
            app,
            tunnel,
            records,
        };
        match self.make(&api, &mut note, &mut made, found, &emails) {
            Ok(()) => {
                self.say_done(&name);
                Ok(())
            }
            Err(error) => Err(self.undo(&api, &mut note, made, ours, error)),
        }
    }

    fn make(
        &mut self,
        api: &Api,
        note: &mut Note,
        made: &mut Vec<Made>,
        found: Found,
        emails: &[String],
    ) -> Result<()> {
        let account = note.account.clone();
        let pin = match found.pin {
            Some(id) => id,
            None => {
                made.push(Made::Provider);
                let id = api.create_pin_provider(&account)?.id;
                note.provider = Some(id.clone());
                self.write_note(note)?;
                self.system
                    .say("Added the login method \"One-time PIN\" to Zero Trust.");
                id
            }
        };

        let app_body = app_body(note, &pin, emails);
        let app = match found.app {
            Some(old) => {
                let app = api.save_app(&account, Some(&old.id), &app_body)?;
                // Somebody who is no longer on the list may still be logged in
                api.end_sessions(&account, &old.id)?;
                app
            }
            None => {
                made.push(Made::App);
                api.save_app(&account, None, &app_body)?
            }
        };
        note.app = Some(app.id.clone());
        self.write_note(note)?;
        ensure!(
            !app.aud.is_empty(),
            "Cloudflare did not name the audience of the application"
        );

        let tunnel = match found.tunnel {
            Some(tunnel) => tunnel,
            None => {
                made.push(Made::Tunnel);
                api.create_tunnel(&account, &note.tunnel_name())?
            }
        };
        note.tunnel = Some(tunnel.id.clone());
        self.write_note(note)?;
        api.configure_tunnel(
            &account,
            &tunnel.id,
            &ingress(&note.name, &found.team, &app.aud),
        )?;

        if read_host(&note.dir).as_deref() != Some(note.name.as_str()) {
            made.push(Made::Host);
            write_host(&note.dir, Some(&note.name))?;
        }

        if !self.paths.lib.join(PROGRAM).exists() {
            made.push(Made::Program);
        }
        self.install_program()?;
        let token = api.tunnel_token(&account, &tunnel.id)?;
        if !self.paths.etc.join(TOKEN).exists() {
            made.push(Made::Token);
        }
        write_file(&self.paths.etc.join(TOKEN), token.as_bytes(), 0o600)?;
        if !self.paths.units.join(SERVICE).exists() {
            made.push(Made::Service);
        }
        self.write_unit()?;
        self.system.systemctl(&["enable", "--quiet", SERVICE])?;
        self.system.systemctl(&["restart", SERVICE])?;
        self.system.say("Waiting for the tunnel to connect...");
        self.wait_connected()?;

        let target = format!("{}.cfargotunnel.com", tunnel.id);
        let right = |r: &&Record| r.kind == "CNAME" && r.content == target && r.proxied;
        let record = match found.records.iter().find(right) {
            Some(record) => record.id.clone(),
            None => {
                // One of ours that points elsewhere
                for old in &found.records {
                    api.delete_record(&note.zone, &old.id)?;
                }
                made.push(Made::Record);
                api.create_record(&note.zone, &note.name, &target)?.id
            }
        };
        note.record = Some(record);
        self.write_note(note)
    }

    /// Removes what this run made, the newest first, and says what is left.
    fn undo(
        &mut self,
        api: &Api,
        note: &mut Note,
        made: Vec<Made>,
        ours: bool,
        error: anyhow::Error,
    ) -> anyhow::Error {
        self.system
            .say("That did not work. Removing what was made...");
        let mut left = Vec::new();
        for item in made.iter().rev() {
            // Without the guard of Access, a name that still leads here would be open.
            // And the record is only known to be ours while its tunnel is noted
            let kept = matches!(*item, Made::Tunnel | Made::App)
                && left.iter().any(|(i, _)| *i == Made::Record);
            let result = if kept {
                Err(anyhow!("kept, because its DNS record could not be removed"))
            } else {
                self.remove(api, note, *item)
            };
            if let Err(problem) = result {
                left.push((*item, format!("{}: {problem:#}", describe(*item, note))));
            }
            // Kept up to date, so that disconnect finds what is left
            let _ = self.write_note(note);
        }
        if !ours && left.is_empty() {
            let _ = remove_file(&self.paths.etc.join(NOTE));
        }
        if left.is_empty() {
            return error.context("nothing that this run made is left");
        }
        let left: Vec<String> = left
            .into_iter()
            .map(|(_, text)| format!("  {text}"))
            .collect();
        error.context(format!(
            "these could NOT be removed, run `sudo kisinode dashboard disconnect` or remove them by hand:\n{}",
            left.join("\n")
        ))
    }

    fn remove(&mut self, api: &Api, note: &mut Note, item: Made) -> Result<()> {
        match item {
            Made::Record => self.remove_record(api, note),
            Made::Service => self.remove_service(),
            Made::Token => remove_file(&self.paths.etc.join(TOKEN)),
            Made::Program => self.remove_program(),
            Made::Host => restore_host(note),
            Made::Tunnel => self.remove_tunnel(api, note),
            Made::App => remove_app(api, note),
            Made::Provider => {
                // None existed before, so any that exists now is from this run
                for provider in api.providers(&note.account)? {
                    if provider.kind == "onetimepin" {
                        api.delete_provider(&note.account, &provider.id)?;
                    }
                }
                note.provider = None;
                Ok(())
            }
        }
    }

    /// Records that lead to our tunnel, and the one that was noted.
    fn remove_record(&mut self, api: &Api, note: &mut Note) -> Result<()> {
        // A run that was stopped may have made a tunnel without noting it
        if note.tunnel.is_none() {
            note.tunnel = find_tunnel(api, note)?.map(|t| t.id);
        }
        for record in api.records(&note.zone, &note.name)? {
            if is_our_record(&record, note) {
                api.delete_record(&note.zone, &record.id)?;
            }
        }
        note.record = None;
        Ok(())
    }

    fn remove_tunnel(&mut self, api: &Api, note: &mut Note) -> Result<()> {
        if let Some(tunnel) = find_tunnel(api, note)? {
            // Cloudflare needs a moment to notice that the connector has stopped
            let mut tries = 0;
            while let Err(error) = api.delete_tunnel(&note.account, &tunnel.id) {
                tries += 1;
                if tries == 10 {
                    return Err(error);
                }
                self.system.wait();
            }
        }
        note.tunnel = None;
        Ok(())
    }

    pub fn disconnect(&mut self, dir: Option<&Path>, local_only: bool) -> Result<()> {
        self.system.check()?;
        let note = self.read_note()?;
        let Some(mut note) = note else {
            self.remove_local()?;
            self.system
                .say("This server was not connected. Removed what was left of a tunnel here.");
            return Ok(());
        };
        if let Some(dir) = dir {
            note.dir = dir.to_owned();
        }
        if local_only {
            self.remove_local()?;
            restore_host(&note)?;
            remove_file(&self.paths.etc.join(NOTE))?;
            self.system.say(&format!(
                "Removed the tunnel from this server. These are still at Cloudflare, remove them by hand:\n\
                 \x20 DNS record {name} (zone {zone})\n\
                 \x20 tunnel \"{tunnel}\" (https://one.dash.cloudflare.com/, Networks > Tunnels)\n\
                 \x20 Access application \"{app}\" (Access > Applications)",
                name = note.name,
                zone = note.zone,
                tunnel = note.tunnel_name(),
                app = note.app_name(),
            ));
            return Ok(());
        }
        self.explain_token(&note.name);
        let api = self.api()?;
        let failed = |what: &str| {
            format!(
                "cannot remove {what}. What is left is noted, so run this again (or with --local-only)"
            )
        };
        // The name goes first and the guard after everything that leads to it
        self.remove_record(&api, &mut note)
            .with_context(|| failed("the DNS record"))?;
        self.write_note(&note)?;
        self.remove_service()
            .with_context(|| failed("the service"))?;
        self.remove_tunnel(&api, &mut note)
            .with_context(|| failed("the tunnel"))?;
        self.write_note(&note)?;
        remove_app(&api, &mut note).with_context(|| failed("the Access application"))?;
        self.write_note(&note)?;
        self.remove_local()?;
        restore_host(&note)?;
        remove_file(&self.paths.etc.join(NOTE))?;
        self.system.say(&format!(
            "Disconnected {}. The dashboard answers to this machine only again.\n\
             The login method \"One-time PIN\" of Zero Trust stays, as other applications may use it.\n\
             Now delete the API token: {TOKENS_PAGE}",
            note.name
        ));
        Ok(())
    }

    /// Brings this server in line with this version of the program, without a
    /// token. The installer runs it after every update.
    pub fn repair(&mut self) -> Result<()> {
        self.system.check()?;
        if self.read_note()?.is_none() {
            return Ok(());
        }
        ensure!(
            self.paths.etc.join(TOKEN).exists(),
            "the token of the tunnel is missing. Run `sudo kisinode dashboard connect` again"
        );
        let new_service = !self.paths.units.join(SERVICE).exists();
        let new_program = self.install_program()?;
        let new_unit = self.write_unit()?;
        if new_service {
            self.system.systemctl(&["enable", "--quiet", SERVICE])?;
        } else if self
            .system
            .systemctl(&["is-enabled", "--quiet", SERVICE])
            .is_err()
        {
            // Switched off on purpose
            return Ok(());
        }
        if new_service || new_program || new_unit {
            self.system.systemctl(&["restart", SERVICE])?;
            self.wait_connected()?;
            self.system
                .say("The tunnel of the dashboard is up to date.");
        }
        Ok(())
    }

    fn api(&mut self) -> Result<Api> {
        let token = self.system.ask("API token (stays invisible): ", true)?;
        let trimmed = Zeroizing::new(token.trim().to_owned());
        // Also keeps anything out of the header that does not belong there
        ensure!(
            !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_graphic()),
            "that is not an API token"
        );
        Api::new(&self.api, trimmed)
    }

    fn explain_token(&mut self, name: &str) {
        let permissions: Vec<String> = PERMISSIONS
            .iter()
            .map(|(_, _, text)| format!("  {text}"))
            .collect();
        self.system.say(&format!(
            "Cloudflare needs an API token. This link fills in the form:\n\n  {}\n\n\
             Check that it has these permissions, and add any that is missing:\n{}\n\n\
             Under Zone Resources choose only the zone of {name}, and let the token expire in one day.\n\
             It is only kept in memory while this runs.\n",
            token_link(),
            permissions.join("\n")
        ));
    }

    fn say_done(&mut self, name: &str) {
        self.system.say(&format!(
            "\nDone. Open https://{name}\n\
             Cloudflare first sends a code to your email address. Then the dashboard asks for its own\n\
             login code. To get a new one, run this here on the server, not on your computer:\n\
             \x20 curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh -s -- code\n\
             A new DNS name can take a minute.\n\n\
             Now delete the API token, it is not needed anymore: {TOKENS_PAGE}"
        ));
    }

    /// Puts the pinned cloudflared in place. Returns whether it changed anything.
    fn install_program(&mut self) -> Result<bool> {
        let path = self.paths.lib.join(PROGRAM);
        if fs::read(&path).is_ok_and(|bytes| sha256(&bytes) == self.release.sha256) {
            return Ok(false);
        }
        self.system
            .say(&format!("Downloading cloudflared {VERSION}..."));
        let bytes = self.system.download(&self.release.url)?;
        ensure!(
            sha256(&bytes) == self.release.sha256,
            "the downloaded cloudflared is not the expected file (wrong SHA-256)"
        );
        create_dir(&self.paths.lib)?;
        write_file(&path, &bytes, 0o755)?;
        Ok(true)
    }

    fn write_unit(&mut self) -> Result<bool> {
        let path = self.paths.units.join(SERVICE);
        let text = unit_text(&self.paths);
        if fs::read_to_string(&path).is_ok_and(|old| old == text) {
            return Ok(false);
        }
        write_file(&path, text.as_bytes(), 0o644)?;
        self.system.systemctl(&["daemon-reload"])?;
        Ok(true)
    }

    fn wait_connected(&mut self) -> Result<()> {
        for _ in 0..PATIENCE {
            if self.system.tunnel_connected() {
                return Ok(());
            }
            self.system.wait();
        }
        bail!(
            "the tunnel did not connect within {PATIENCE} seconds. Is outgoing port 7844 open? See: sudo journalctl -u {SERVICE} -e"
        )
    }

    fn remove_service(&mut self) -> Result<()> {
        let path = self.paths.units.join(SERVICE);
        if path.exists() {
            self.system
                .systemctl(&["disable", "--now", "--quiet", SERVICE])?;
            remove_file(&path)?;
            self.system.systemctl(&["daemon-reload"])?;
        }
        Ok(())
    }

    fn remove_program(&mut self) -> Result<()> {
        remove_file(&self.paths.lib.join(PROGRAM))?;
        // Only if nothing else is in it
        let _ = fs::remove_dir(&self.paths.lib);
        Ok(())
    }

    fn remove_local(&mut self) -> Result<()> {
        self.remove_service()?;
        remove_file(&self.paths.etc.join(TOKEN))?;
        self.remove_program()
    }

    fn read_note(&self) -> Result<Option<Note>> {
        let path = self.paths.etc.join(NOTE);
        match fs::read(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .with_context(|| format!("{} is damaged", path.display())),
        }
    }

    fn write_note(&self, note: &Note) -> Result<()> {
        create_dir(&self.paths.etc)?;
        let text = serde_json::to_vec_pretty(note)?;
        write_file(&self.paths.etc.join(NOTE), &text, 0o600)
    }
}

/// What was there before the run.
struct Found {
    team: String,
    pin: Option<String>,
    app: Option<App>,
    tunnel: Option<Tunnel>,
    records: Vec<Record>,
}

fn describe(item: Made, note: &Note) -> String {
    match item {
        Made::Record => format!("DNS record {}", note.name),
        Made::Service => format!("service {SERVICE}"),
        Made::Token => "the token of the tunnel".into(),
        Made::Program => "cloudflared".into(),
        Made::Host => "the public name of the dashboard".into(),
        Made::Tunnel => format!("tunnel \"{}\"", note.tunnel_name()),
        Made::App => format!("Access application \"{}\"", note.app_name()),
        Made::Provider => "login method One-time PIN".into(),
    }
}

/// The zone with the longest name that `name` ends with, label by label.
fn find_zone(api: &Api, name: &str) -> Result<api::Zone> {
    let labels: Vec<&str> = name.split('.').collect();
    for start in 0..labels.len() - 1 {
        let suffix = labels[start..].join(".");
        let zone = api.zones(&suffix)?.into_iter().find(|z| z.name == suffix);
        if let Some(zone) = zone {
            return Ok(zone);
        }
    }
    bail!(
        "no zone of {name} is visible to this token. Add the domain to Cloudflare, or give the token access to its zone. Nothing was changed"
    )
}

/// By its noted id, or by the name only this command gives.
fn find_app(api: &Api, note: &Note) -> Result<Option<App>> {
    let apps = api.apps(&note.account, &note.name)?;
    let ours = |a: &App| Some(&a.id) == note.app.as_ref() || a.name == note.app_name();
    Ok(apps.into_iter().find(ours))
}

fn find_tunnel(api: &Api, note: &Note) -> Result<Option<Tunnel>> {
    Ok(api
        .tunnels(&note.account, &note.tunnel_name())?
        .into_iter()
        .next())
}

fn remove_app(api: &Api, note: &mut Note) -> Result<()> {
    // Its policy belongs to it and goes with it
    if let Some(app) = find_app(api, note)? {
        api.delete_app(&note.account, &app.id)?;
    }
    note.app = None;
    Ok(())
}

fn is_our_record(record: &Record, note: &Note) -> bool {
    let leads_here = note.tunnel.as_ref().is_some_and(|tunnel| {
        record.kind == "CNAME" && record.content == format!("{tunnel}.cfargotunnel.com")
    });
    Some(&record.id) == note.record.as_ref() || leads_here
}

fn app_body(note: &Note, pin: &str, emails: &[String]) -> Value {
    let include: Vec<Value> = emails
        .iter()
        .map(|email| json!({"email": {"email": email}}))
        .collect();
    json!({
        "type": "self_hosted",
        "name": note.app_name(),
        "domain": note.name,
        "destinations": [{"type": "public", "uri": note.name}],
        "session_duration": "24h",
        // Only the code by email: any address that is given can use it, and no
        // other login of the account can reach a validator by accident
        "allowed_idps": [pin],
        "auto_redirect_to_identity": true,
        "app_launcher_visible": false,
        "policies": [{
            "name": "Operators of the validator",
            "decision": "allow",
            "precedence": 1,
            "include": include,
        }],
    })
}

/// cloudflared also checks the login of Access on every request itself.
fn ingress(name: &str, team: &str, audience: &str) -> Value {
    json!({"config": {"ingress": [
        {
            "hostname": name,
            "service": DASHBOARD,
            "originRequest": {
                "access": {"required": true, "teamName": team, "audTag": [audience]},
            },
        },
        {"service": "http_status:404"},
    ]}})
}

fn unit_text(paths: &Paths) -> String {
    let program = paths.lib.join(PROGRAM);
    let token = paths.etc.join(TOKEN);
    format!(
        "# Written by `kisinode dashboard connect`. It is replaced on updates, so put changes
# into a drop-in: sudo systemctl edit {SERVICE}
[Unit]
Description=Tunnel of the Kisinode dashboard (cloudflared)
Wants=network-online.target
After=network-online.target
StartLimitIntervalSec=0

[Service]
DynamicUser=yes
# The token is never on the command line or in the environment
LoadCredential=token:{token}
ExecStart={program} tunnel --no-autoupdate --metrics {metrics} run --token-file /run/credentials/{SERVICE}/token
Restart=always
RestartSec=5
LimitCORE=0
MemorySwapMax=0

NoNewPrivileges=yes
CapabilityBoundingSet=
AmbientCapabilities=
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
RestrictNamespaces=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK
LockPersonality=yes
MemoryDenyWriteExecute=yes
SystemCallArchitectures=native
SystemCallFilter=@system-service
# A setup of cloudflared that is there already must not change this one
InaccessiblePaths=-/etc/cloudflared -/usr/local/etc/cloudflared -/var/lib/kisinode

[Install]
WantedBy=multi-user.target
",
        token = token.display(),
        program = program.display(),
        metrics = system::METRICS,
    )
}

fn token_link() -> String {
    let keys: Vec<Value> = PERMISSIONS
        .iter()
        .map(|(key, kind, _)| json!({"key": key, "type": kind}))
        .collect();
    let encoded: String = Value::from(keys)
        .to_string()
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!(
        "{TOKENS_PAGE}?permissionGroupKeys={encoded}&accountId=*&zoneId=all&name=Kisinode%20dashboard"
    )
}

/// Lower case, and at least two labels as a zone has.
fn host_name(name: &str) -> Result<String> {
    let name = name.trim().to_ascii_lowercase();
    let is_label = |label: &str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let labels: Vec<&str> = name.split('.').collect();
    let last_is_number = labels
        .last()
        .is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit()));
    ensure!(
        name.len() <= 253
            && labels.len() >= 2
            && labels.iter().all(|l| is_label(l))
            && !last_is_number,
        "{name} is not the name of a host, such as validator.example.com"
    );
    Ok(name)
}

fn email_list(text: &str) -> Result<Vec<String>> {
    let emails: Vec<String> = text
        .split([',', ';', ' '])
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    ensure!(!emails.is_empty(), "at least one email address is needed");
    for email in &emails {
        let valid = email.split_once('@').is_some_and(|(user, domain)| {
            !user.is_empty() && domain.contains('.') && !domain.contains('@')
        }) && email.len() <= 254
            && email.chars().all(|c| c.is_ascii_graphic());
        ensure!(valid, "{email} is not an email address");
    }
    Ok(emails)
}

/// Root reads this in a folder that belongs to the user of the node, so only a short
/// file of its own is read, never a link, and only a name comes out of it.
fn read_host(dir: &Path) -> Option<String> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use rustix::fs::OFlags;
        // Without blocking, or a pipe put there would stop the command
        let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
        std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, flags.bits().cast_signed());
    }
    let file = options.open(dir.join("dashboard-host")).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_HOST_FILE + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_HOST_FILE {
        return None;
    }
    host_name(&text).ok()
}

/// Root writes into a folder of the user that runs the node. That user could put a link to
/// another one there at any moment, so the folder is opened once, and not if it is a link.
#[cfg(target_os = "linux")]
fn write_host(dir: &Path, name: Option<&str>) -> Result<()> {
    use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
    let flags = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::DIRECTORY;
    let mut options = fs::OpenOptions::new();
    options.read(true).custom_flags(flags.bits().cast_signed());
    let folder = options.open(dir);
    let folder = folder.with_context(|| format!("{} is not a folder", dir.display()))?;
    let same = format!("/proc/self/fd/{}", folder.as_raw_fd());
    dashboard::write_host(Path::new(&same), name)
}

#[cfg(not(target_os = "linux"))]
fn write_host(dir: &Path, name: Option<&str>) -> Result<()> {
    dashboard::write_host(dir, name)
}

/// Puts the public name of before back, unless somebody has set another since.
fn restore_host(note: &Note) -> Result<()> {
    if read_host(&note.dir).as_deref() == Some(note.name.as_str()) {
        let previous = note.previous_host.as_deref();
        let previous = previous.and_then(|name| host_name(name).ok());
        write_host(&note.dir, previous.as_deref())?;
    }
    Ok(())
}

/// From the TLS library, which has it anyway.
fn sha256(bytes: &[u8]) -> String {
    let suite = rustls::crypto::ring::cipher_suite::TLS13_AES_128_GCM_SHA256;
    let suite = suite.tls13().expect("a suite of TLS 1.3");
    hex(suite.common.hash_provider.hash(bytes).as_ref())
}

fn create_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("cannot make {}", path.display()))
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("cannot remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Replaces the file in one step, with these rights from the first byte on.
fn write_file(path: &Path, content: &[u8], mode: u32) -> Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}", hex(&random::<8>())));
    let temporary = PathBuf::from(temporary);
    let write = || -> std::io::Result<()> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, mode);
        let mut file = options.open(&temporary)?;
        // The umask may have taken rights away
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(mode))?;
        file.write_all(content)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    };
    write()
        .inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
        })
        .with_context(|| format!("cannot write {}", path.display()))
}
