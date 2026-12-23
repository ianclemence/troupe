//! The `troupe` command-line interface.
//!
//! The CLI is thin: it resolves a layout, opens the store, builds the shared
//! capability registry and dispatches. Every operation below therefore goes
//! through exactly the same permission, approval, budget and audit path as the
//! MCP server, which is what makes the rules checkable rather than asserted.

use std::sync::Arc;

use clap::{Parser, Subcommand};

use troupe_core::{Actor, Approval, Ctx, InvokeRequest, Paths, Registry, Settings, Store, Surface, TroupeError};

mod bootstrap;
mod render;
mod tui_backend;

use bootstrap::{build, build_with};
use tui_backend::CliBackend;

/// Open a URL in the default browser, or do nothing when that is not possible.
fn opener(url: &str) -> bool {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    r.is_ok()
}

#[derive(Parser, Debug)]
#[command(
    name = "troupe",
    version,
    about = "AI UGC studio: personas, media generation over OpenRouter, and an MCP surface",
    verbatim_doc_comment
)]
struct Cli {
    /// Emit machine-readable JSON.
    #[arg(long, global = true)]
    json: bool,
    /// Show what an operation would do, and change nothing.
    #[arg(long, global = true)]
    plan: bool,
    /// Approve an approval-gated operation without prompting. A person sets
    /// this deliberately; agents never can.
    #[arg(long, short = 'y', global = true)]
    yes: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// List the capability domains.
    Groups,
    /// List capabilities, optionally by group or query.
    Capabilities {
        #[arg(long)]
        group: Option<String>,
        query: Option<String>,
    },
    /// Describe one capability, including its argument schema.
    Describe { id: String },
    /// Invoke a capability by id. `args` is JSON or key=value pairs.
    Call {
        id: String,
        /// Capability arguments: key=value pairs, or one JSON object / @args.json.
        /// `--run` and `--key` may follow them.
        args: Vec<String>,
        /// Run id to attach to the audit trail.
        #[arg(long)]
        run: Option<String>,
        /// Idempotency key.
        #[arg(long)]
        key: Option<String>,
    },
    /// Create, list or inspect personas.
    Persona {
        #[command(subcommand)]
        cmd: PersonaCmd,
    },
    /// Produce a UGC reel for a persona.
    Reel {
        #[arg(long)]
        persona: String,
        #[arg(long)]
        product: String,
        #[arg(long)]
        brief: String,
        #[arg(long)]
        platform: Option<String>,
        #[arg(long)]
        seconds: Option<i64>,
        #[arg(long)]
        mode: Option<String>,
        #[arg(long)]
        video_model: Option<String>,
        #[arg(long)]
        text_model: Option<String>,
        #[arg(long)]
        no_voiceover: bool,
    },
    /// Approve or decline a pending approval token.
    Approvals {
        #[command(subcommand)]
        cmd: ApprovalCmd,
    },
    /// Show the spend ledger and budget.
    Ledger,
    /// Run the MCP server on stdio.
    Mcp {
        /// Name the calling client in the audit trail.
        #[arg(long, default_value = "mcp-client")]
        client: String,
        /// Print the tool list and exit.
        #[arg(long)]
        list: bool,
    },
    /// Serve the web app on loopback.
    Web {
        /// Port; 0 asks the OS to choose one.
        #[arg(long, default_value_t = 4317)]
        port: u16,
        /// Print the URL and exit without serving (a dry check).
        #[arg(long)]
        print: bool,
        /// Serve without opening a browser window.
        #[arg(long)]
        no_open: bool,
        /// Reachable from phones and other devices on your network: bind all
        /// interfaces and accept this machine's IP in the Host header. The
        /// bearer token and origin check still apply. Off by default (loopback only).
        #[arg(long)]
        lan: bool,
    },
    /// Open the terminal dashboard.
    Tui,
    /// List the built-in and user skills.
    Skills {
        /// A skill name to show its body; omit to list.
        name: Option<String>,
    },
    /// Render a reel run's assets into one .mp4.
    Render {
        /// The run id.
        run: String,
        #[arg(long)]
        output: Option<String>,
    },
    /// Produce hook variants (Hook Multiplier).
    Hooks {
        #[arg(long)]
        persona: String,
        #[arg(long)]
        product: String,
        #[arg(long)]
        brief: String,
        #[arg(long)]
        count: Option<u32>,
        #[arg(long)]
        hook: Vec<String>,
        #[arg(long)]
        platform: Option<String>,
        #[arg(long)]
        seconds: Option<i64>,
    },
    /// List the built-in viral hook formats.
    Formats,
    /// Create and manage production projects (campaigns, series, microdramas).
    Project {
        #[command(subcommand)]
        cmd: ProjectCmd,
    },
    /// Plan and produce a series start to finish.
    Series {
        #[command(subcommand)]
        cmd: SeriesCmd,
    },
    /// Character packs: list, inspect, resolve and validate creators.
    Pack {
        #[command(subcommand)]
        cmd: PackCmd,
    },
    /// Beat scripts and clips: plan, render, cost and compose.
    Beat {
        #[command(subcommand)]
        cmd: BeatCmd,
    },
    /// Show which publishing platforms are configured.
    Social,
    /// Publish a rendered reel (human-only: approve with `approvals approve`).
    Publish {
        #[arg(long)]
        run: String,
        #[arg(long)]
        platform: Option<String>,
        #[arg(long)]
        caption: Option<String>,
        #[arg(long)]
        account: Option<String>,
    },
    /// Open the desktop window.
    App,
    /// Check the environment.
    Doctor,
}

#[derive(Subcommand, Debug)]
enum PersonaCmd {
    /// Create or update a persona.
    Set {
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        handle: Option<String>,
        /// JSON for the identity object, e.g. `{"reference_images":["https://..."]}`.
        #[arg(long)]
        identity: Option<String>,
        /// JSON for the voice object, e.g. `{"model":"elevenlabs/eleven-v3","voice":"sarah"}`.
        #[arg(long)]
        voice: Option<String>,
        /// JSON for the brand kit.
        #[arg(long)]
        brand_kit: Option<String>,
        #[arg(long)]
        status: Option<String>,
    },
    /// List personas.
    List {
        #[arg(long)]
        status: Option<String>,
    },
    /// Show one persona.
    Get { id: String },
    /// Delete a persona.
    Delete { id: String },
}

#[derive(Subcommand, Debug)]
enum ProjectCmd {
    /// Create a project.
    Create {
        title: String,
        #[arg(long, default_value = "ugc")]
        kind: String,
        #[arg(long, default_value = "")]
        brief: String,
    },
    /// List projects.
    List,
    /// Show a project with its episodes, scenes and shots.
    Get { id: String },
}

#[derive(Subcommand, Debug)]
enum SeriesCmd {
    /// Plan a series (episodes → scenes → shots) from the project brief.
    Plan {
        project: String,
        #[arg(long)]
        episodes: Option<u32>,
        #[arg(long)]
        scenes: Option<u32>,
        #[arg(long)]
        cast: Vec<String>,
    },
    /// Produce an episode (or all): shots and voiceover (render separately with episode.render).
    Produce {
        project: String,
        #[arg(long)]
        episode: Option<String>,
        #[arg(long, default_value = "video")]
        mode: String,
    },
    /// Plan (if needed) and produce the whole series.
    Run {
        project: String,
        #[arg(long)]
        episodes: Option<u32>,
        #[arg(long)]
        cast: Vec<String>,
    },
}

#[derive(Subcommand, Debug)]
enum PackCmd {
    /// List the character packs (folders under `characters/`).
    List,
    /// Show one character pack and its reference files.
    Get { id: String },
    /// Resolve a character + look into its identity prompt and references.
    Resolve {
        character: String,
        #[arg(long)]
        look: String,
        #[arg(long)]
        expression: Option<String>,
    },
    /// Validate the character packs and the reference files they name.
    Validate {
        #[arg(long)]
        id: Option<String>,
    },
    /// List the clip scripts under `content/`.
    Scripts {
        #[arg(long)]
        character: Option<String>,
    },
    /// Show one clip script with its validation state.
    Script {
        id: String,
        #[arg(long)]
        character: Option<String>,
    },
    /// List the promo features in `config/promo_features.json`.
    Promo,
}

#[derive(Subcommand, Debug)]
enum BeatCmd {
    /// Route a script into a per-beat plan with a cost estimate (no spend).
    Plan {
        script: String,
        #[arg(long)]
        character: Option<String>,
        #[arg(long)]
        look: Option<String>,
    },
    /// Generate and assemble a clip from a beat script.
    Render {
        script: String,
        /// `preview` (no provider calls; pack stills stand in) or `live`.
        #[arg(long)]
        mode: Option<String>,
        #[arg(long)]
        output: Option<String>,
        #[arg(long)]
        character: Option<String>,
        #[arg(long)]
        look: Option<String>,
        /// `WxH`; defaults to the pack's generation_defaults.resolution.
        #[arg(long)]
        resolution: Option<String>,
        /// Do not wait for submitted video jobs to finish.
        #[arg(long)]
        no_poll: bool,
        /// Maximum seconds to wait for a video job.
        #[arg(long)]
        wait: Option<u64>,
    },
    /// Read the per-clip cost ledger (`data/cost_log.csv`).
    Cost {
        #[arg(long)]
        clip: Option<String>,
    },
    /// Compose a beat script from a brief with the text model.
    Compose {
        #[arg(long)]
        character: String,
        #[arg(long)]
        brief: String,
        #[arg(long)]
        look: Option<String>,
        #[arg(long)]
        hook_format: Option<String>,
        #[arg(long)]
        target_duration: Option<f64>,
        #[arg(long)]
        promo_feature: Option<String>,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        model: Option<String>,
        /// Return the composed script without saving it under content/.
        #[arg(long)]
        dry_preview: bool,
    },
}

#[derive(Subcommand, Debug)]
enum ApprovalCmd {
    /// List pending (or all) approvals.
    List {
        /// Show only pending, granted or denied.
        #[arg(long)]
        state: Option<String>,
    },
    /// Approve a token and run the stored invocation.
    Approve { token: String },
    /// Decline a token.
    Deny { token: String },
}

/// This machine's LAN IPv4 address, used to print the address a phone can open.
fn lan_ip() -> Option<String> {
    let out = std::process::Command::new("sh").arg("-c").arg("hostname -I 2>/dev/null || ip -4 addr show scope global 2>/dev/null | awk '/inet / {print $2}' | cut -d/ -f1").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.split_whitespace().find(|t| t.parse::<std::net::Ipv4Addr>().is_ok() && !t.starts_with("127.")).map(str::to_string)
}

fn main() {
    let cli = Cli::parse();
    let code = match run(cli) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("troupe: {e}");
            2
        }
    };
    std::process::exit(code);
}

fn run(cli: Cli) -> Result<(), TroupeError> {
    let paths = Paths::discover()?;
    let settings = Arc::new(Settings::load(&paths.settings_file()));
    let store = Arc::new(Store::open(&paths.db())?);
    let paths = Arc::new(paths);
    let ctx = Ctx::new(store.clone(), paths.clone(), settings.clone(), Actor::human(Surface::Cli), Surface::Cli);

    match &cli.command {
        Command::Groups => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let groups = registry.groups();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&groups).unwrap());
            } else {
                for g in groups {
                    println!("{:<14} {}", g["group"].as_str().unwrap_or(""), g["capabilities"]);
                }
            }
            Ok(())
        }
        Command::Capabilities { group, query } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let caps = registry.search(query.as_deref(), group.as_deref(), 500);
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&caps).unwrap());
            } else {
                for c in caps {
                    let flags = render::flags(&c);
                    println!("{:<24} {:<10} {}{}", c["id"].as_str().unwrap_or(""), c["tier"].as_str().unwrap_or(""), c["summary"].as_str().unwrap_or(""), flags);
                }
            }
            Ok(())
        }
        Command::Describe { id } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let cap = registry.get(id).ok_or_else(|| TroupeError::not_found(format!("no capability `{id}`")))?;
            let info = cap.info();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&info).unwrap());
            } else {
                println!("{} — {}", info["id"].as_str().unwrap_or(""), info["summary"].as_str().unwrap_or(""));
                println!("tier: {}", info["tier"].as_str().unwrap_or(""));
                println!("requires approval: {}", info["requires_approval"]);
                println!("agent safe: {}", info["agent_safe"]);
                println!("human only: {}", info["human_only"]);
                println!("idempotent: {}", info["idempotent"]);
                println!("dry-run: {}", info["supports_dry_run"]);
                if !info["description"].as_str().unwrap_or("").is_empty() {
                    println!("{}", info["description"].as_str().unwrap_or(""));
                }
                println!("args:\n{}", serde_json::to_string_pretty(&info["args_schema"]).unwrap());
            }
            Ok(())
        }
        Command::Call { id, args, run, key } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let args_value = render::parse_args(args)?;
            let mut req = InvokeRequest::new(id).args(args_value).dry_run(cli.plan);
            if let Some(r) = run {
                req = req.run(r.clone());
            }
            if let Some(k) = key {
                req = req.idempotency_key(k.clone());
            }
            let approval = if cli.yes { Approval::Granted } else { Approval::NotRequired };
            let mut call_ctx = ctx.clone();
            call_ctx.surface = Surface::Cli;
            let result = registry.dispatch(&call_ctx, &req, approval)?;
            print_result(&cli, &result.to_json());
            Ok(())
        }
        Command::Persona { cmd } => {
            let mut reg = Registry::new();
            troupe_persona::register(&mut reg)?;
            match cmd {
                PersonaCmd::Set { id, name, handle, identity, voice, brand_kit, status } => {
                    let args = serde_json::json!({
                        "id": id, "name": name, "handle": handle,
                        "identity": render::parse_json_opt(identity)?,
                        "voice": render::parse_json_opt(voice)?,
                        "brand_kit": render::parse_json_opt(brand_kit)?,
                        "status": status,
                    });
                    // Drop nulls so the merge only touches supplied fields.
                    let args = render::without_nulls(args);
                    let req = InvokeRequest::new("persona.set").args(args).dry_run(cli.plan);
                    let r = reg.dispatch(&ctx, &req, if cli.yes { Approval::Granted } else { Approval::NotRequired })?;
                    print_result(&cli, &r.to_json());
                }
                PersonaCmd::List { status } => {
                    let req = InvokeRequest::new("persona.list").args(serde_json::json!({"status": status}));
                    let r = reg.dispatch(&ctx, &req, Approval::NotRequired)?;
                    print_result(&cli, &r.to_json());
                }
                PersonaCmd::Get { id } => {
                    let req = InvokeRequest::new("persona.get").args(serde_json::json!({"id": id}));
                    let r = reg.dispatch(&ctx, &req, Approval::NotRequired)?;
                    print_result(&cli, &r.to_json());
                }
                PersonaCmd::Delete { id } => {
                    let req = InvokeRequest::new("persona.delete").args(serde_json::json!({"id": id})).dry_run(cli.plan);
                    let r = reg.dispatch(&ctx, &req, if cli.yes { Approval::Granted } else { Approval::NotRequired })?;
                    print_result(&cli, &r.to_json());
                }
            }
            Ok(())
        }
        Command::Reel { persona, product, brief, platform, seconds, mode, video_model, text_model, no_voiceover } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let args = render::without_nulls(serde_json::json!({
                "persona": persona, "product": product, "brief": brief,
                "platform": platform, "seconds": seconds, "mode": mode,
                "video_model": video_model, "text_model": text_model,
                "voiceover": if *no_voiceover { Some(false) } else { None },
            }));
            let req = InvokeRequest::new("studio.reel").args(args).dry_run(cli.plan);
            let r = registry.dispatch(&ctx, &req, if cli.yes { Approval::Granted } else { Approval::NotRequired })?;
            print_result(&cli, &r.to_json());
            Ok(())
        }
        Command::Approvals { cmd } => match cmd {
            ApprovalCmd::List { state } => {
                let list = store.list_approvals(state.as_deref())?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&list_to_json(&list)).unwrap());
                } else if list.is_empty() {
                    println!("no approvals");
                } else {
                    for a in &list {
                        println!("{}  {:<8} {}  {}", a.token, a.state, a.capability, a.plan.get("summary").and_then(|v| v.as_str()).unwrap_or(""));
                    }
                }
                Ok(())
            }
            ApprovalCmd::Approve { token } => {
                let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
                let r = registry.approve(&ctx, token)?;
                print_result(&cli, &r.to_json());
                Ok(())
            }
            ApprovalCmd::Deny { token } => {
                let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
                registry.deny(&ctx, token)?;
                println!("declined {token}");
                Ok(())
            }
        },
        Command::Ledger => {
            let total = store.spend_total(None)?;
            let cap = settings.budget_cap_usd;
            let rows = store.list_spend(50)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({"total_usd": total, "cap_usd": cap, "rows": rows.iter().map(|r| serde_json::json!({
                    "id": r.id, "capability": r.capability, "model": r.model, "kind": r.kind,
                    "estimated_usd": r.estimated_usd, "actual_usd": r.actual_usd, "status": r.status, "job_id": r.job_id, "created_at": r.created_at
                })).collect::<Vec<_>>()})).unwrap());
            } else {
                println!("total ${total:.2} of cap ${cap:.2}");
                for r in &rows {
                    let actual = r.actual_usd.map(|v| format!("${v:.2}")).unwrap_or_else(|| "pending".into());
                    println!("{:<8} {:<20} {:<32} est ${:.2} actual {}  {}", r.status, r.capability, r.model, r.estimated_usd, actual, r.job_id.clone().unwrap_or_default());
                }
            }
            Ok(())
        }
        Command::Mcp { client, list } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let server = troupe_mcp::McpServer::new(Arc::new(registry), ctx.clone(), client.clone());
            if *list {
                println!("{}", serde_json::to_string_pretty(&troupe_mcp::server::tools()).unwrap());
                return Ok(());
            }
            troupe_mcp::run_stdio(&server).map_err(|e| TroupeError::internal(e.to_string()))?;
            Ok(())
        }
        Command::Web { port, print, no_open, lan } => {
            let (ctx, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let mut app_state = troupe_server::AppState::new(std::sync::Arc::new(registry), ctx, *port);
            if *lan {
                app_state = app_state.with_lan();
            }
            let state = std::sync::Arc::new(app_state);
            if *print {
                println!("http://{}/", if *lan { "0.0.0.0" } else { "127.0.0.1" }.to_string() + &format!(":{port}"));
                return Ok(());
            }
            // One runtime owns the server for the whole command: spawning the
            // serve task on a runtime that is then dropped would cancel it.
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|e| TroupeError::internal(e.to_string()))?;
            let (bound, handle) = rt
                .block_on(troupe_server::serve(state, *port))?;
            println!("troupe web: http://{bound}/");
            if *lan {
                // Show the address a phone on the same network should open.
                if let Some(ip) = lan_ip() {
                    println!("on your network: http://{ip}:{}/", bound.port());
                }
                println!("LAN mode is on: the bearer token is still required on every API call. Stop with Ctrl+C.");
            }
            if *no_open {
                println!("serving; Ctrl+C to stop");
            } else {
                println!("opening the browser; Ctrl+C to stop");
                let _ = opener(&format!("http://{bound}/"));
            }
            rt.block_on(handle)
                .map_err(|e| TroupeError::internal(e.to_string()))?;
            Ok(())
        }
        Command::Tui => {
            let (ctx, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            troupe_tui::run(CliBackend { ctx, registry }).map_err(|e| TroupeError::internal(e.to_string()))?;
            Ok(())
        }
        Command::Skills { name } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            match name {
                Some(n) => {
                    let r = registry.dispatch(&ctx, &InvokeRequest::new("skills.get").args(serde_json::json!({"name": n})), Approval::NotRequired)?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&r.outcome.map(|o| o.data)).unwrap());
                    } else if let Some(d) = r.outcome.map(|o| o.data) {
                        println!("{}\n\n{}", d["description"].as_str().unwrap_or(""), d["body"].as_str().unwrap_or(""));
                    }
                }
                None => {
                    let r = registry.dispatch(&ctx, &InvokeRequest::new("skills.list").args(serde_json::json!({})), Approval::NotRequired)?;
                    let skills = r.outcome.map(|o| o.data).unwrap_or_default();
                    if cli.json { println!("{}", serde_json::to_string_pretty(&skills).unwrap()); }
                    else {
                        for s in skills["skills"].as_array().cloned().unwrap_or_default() {
                            println!("{:<22} {}  {}", s["name"].as_str().unwrap_or(""), s["source"].as_str().unwrap_or(""), s["description"].as_str().unwrap_or("").chars().take(70).collect::<String>());
                        }
                    }
                }
            }
            Ok(())
        }
        Command::Render { run, output } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let args = render::without_nulls(serde_json::json!({"run": run, "output": output}));
            let r = registry.dispatch(&ctx, &InvokeRequest::new("render.reel").args(args).dry_run(cli.plan), if cli.yes { Approval::Granted } else { Approval::NotRequired })?;
            print_result(&cli, &r.to_json());
            Ok(())
        }
        Command::Hooks { persona, product, brief, count, hook, platform, seconds } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let args = render::without_nulls(serde_json::json!({
                "persona": persona, "product": product, "brief": brief, "count": count,
                "hooks": if hook.is_empty() { None } else { Some(hook.clone()) },
                "platform": platform, "seconds": seconds,
            }));
            let r = registry.dispatch(&ctx, &InvokeRequest::new("studio.hooks").args(args).dry_run(cli.plan), if cli.yes { Approval::Granted } else { Approval::NotRequired })?;
            print_result(&cli, &r.to_json());
            Ok(())
        }
        Command::Formats => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let r = registry.dispatch(&ctx, &InvokeRequest::new("hooks.formats").args(serde_json::json!({})), Approval::NotRequired)?;
            let data = r.outcome.map(|o| o.data).unwrap_or_default();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&data).unwrap());
            } else {
                for f in data["formats"].as_array().cloned().unwrap_or_default() {
                    println!("{:<20} {:<6} {}", f["id"].as_str().unwrap_or(""), f["benchmark"]["reach_multiple"].as_str().unwrap_or(""), f["template"].as_str().unwrap_or(""));
                }
            }
            Ok(())
        }
        Command::Project { cmd } => match cmd {
            ProjectCmd::Create { title, kind, brief } => {
                let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
                let r = registry.dispatch(&ctx, &InvokeRequest::new("project.create").args(serde_json::json!({"title": title, "kind": kind, "brief": brief})), if cli.yes { Approval::Granted } else { Approval::NotRequired })?;
                print_result(&cli, &r.to_json());
                Ok(())
            }
            ProjectCmd::List => {
                let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
                let r = registry.dispatch(&ctx, &InvokeRequest::new("project.list").args(serde_json::json!({})), Approval::NotRequired)?;
                print_result(&cli, &r.to_json());
                Ok(())
            }
            ProjectCmd::Get { id } => {
                let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
                let r = registry.dispatch(&ctx, &InvokeRequest::new("project.get").args(serde_json::json!({"id": id})), Approval::NotRequired)?;
                print_result(&cli, &r.to_json());
                Ok(())
            }
        },
        Command::Series { cmd } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let approval = if cli.yes { Approval::Granted } else { Approval::NotRequired };
            match cmd {
                SeriesCmd::Plan { project, episodes, scenes, cast } => {
                    let args = render::without_nulls(serde_json::json!({"project": project, "episodes": episodes, "scenes": scenes, "cast": if cast.is_empty() { None } else { Some(cast) }}));
                    let r = registry.dispatch(&ctx, &InvokeRequest::new("series.plan").args(args).dry_run(cli.plan), approval)?;
                    print_result(&cli, &r.to_json());
                }
                SeriesCmd::Produce { project, episode, mode } => {
                    let args = render::without_nulls(serde_json::json!({"project": project, "episode": episode, "mode": mode}));
                    let r = registry.dispatch(&ctx, &InvokeRequest::new("episode.produce").args(args).dry_run(cli.plan), approval)?;
                    print_result(&cli, &r.to_json());
                }
                SeriesCmd::Run { project, episodes, cast } => {
                    let args = render::without_nulls(serde_json::json!({"project": project, "episodes": episodes, "cast": if cast.is_empty() { None } else { Some(cast) }}));
                    let r = registry.dispatch(&ctx, &InvokeRequest::new("series.produce").args(args).dry_run(cli.plan), approval)?;
                    print_result(&cli, &r.to_json());
                }
            }
            Ok(())
        }
        Command::Pack { cmd } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let approval = Approval::NotRequired;
            let args: serde_json::Value = match &cmd {
                PackCmd::List => serde_json::json!({}),
                PackCmd::Get { id } => serde_json::json!({"id": id}),
                PackCmd::Resolve { character, look, expression } => render::without_nulls(serde_json::json!({"character": character, "look": look, "expression": expression})),
                PackCmd::Validate { id } => render::without_nulls(serde_json::json!({"id": id})),
                PackCmd::Scripts { character } => render::without_nulls(serde_json::json!({"character": character})),
                PackCmd::Script { id, character } => render::without_nulls(serde_json::json!({"id": id, "character": character})),
                PackCmd::Promo => serde_json::json!({}),
            };
            let cap = match &cmd {
                PackCmd::List => "cast.list",
                PackCmd::Get { .. } => "cast.get",
                PackCmd::Resolve { .. } => "cast.resolve",
                PackCmd::Validate { .. } => "cast.validate",
                PackCmd::Scripts { .. } => "script.list",
                PackCmd::Script { .. } => "script.get",
                PackCmd::Promo => "promo.list",
            };
            let r = registry.dispatch(&ctx, &InvokeRequest::new(cap).args(args).dry_run(cli.plan), approval)?;
            print_result(&cli, &r.to_json());
            Ok(())
        }
        Command::Beat { cmd } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let approval = if cli.yes { Approval::Granted } else { Approval::NotRequired };
            let (cap, args) = match &cmd {
                BeatCmd::Plan { script, character, look } => ("beat.plan", render::without_nulls(serde_json::json!({"script": script, "character": character, "look": look}))),
                BeatCmd::Render { script, mode, output, character, look, resolution, no_poll, wait } => (
                    "beat.generate",
                    render::without_nulls(serde_json::json!({
                        "script": script, "mode": mode, "output": output, "character": character, "look": look,
                        "resolution": resolution, "poll": if *no_poll { Some(false) } else { None }, "wait_seconds": wait
                    })),
                ),
                BeatCmd::Cost { clip } => ("beat.cost", render::without_nulls(serde_json::json!({"clip": clip}))),
                BeatCmd::Compose { character, brief, look, hook_format, target_duration, promo_feature, id, model, dry_preview } => (
                    "script.compose",
                    render::without_nulls(serde_json::json!({
                        "character": character, "brief": brief, "look": look, "hook_format": hook_format,
                        "target_duration": target_duration, "promo_feature": promo_feature, "id": id, "model": model,
                        "dry_preview": if *dry_preview { Some(true) } else { None }
                    })),
                ),
            };
            let r = registry.dispatch(&ctx, &InvokeRequest::new(cap).args(args).dry_run(cli.plan), approval)?;
            print_result(&cli, &r.to_json());
            Ok(())
        }
        Command::Social => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let r = registry.dispatch(&ctx, &InvokeRequest::new("social.status").args(serde_json::json!({})), Approval::NotRequired)?;
            print_result(&cli, &r.to_json());
            Ok(())
        }
        Command::Publish { run, platform, caption, account } => {
            let (_, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let args = render::without_nulls(serde_json::json!({"run": run, "platform": platform, "caption": caption, "account": account}));
            let r = registry.dispatch(&ctx, &InvokeRequest::new("studio.publish").args(args).dry_run(cli.plan), if cli.yes { Approval::Granted } else { Approval::NotRequired })?;
            print_result(&cli, &r.to_json());
            Ok(())
        }
        Command::App => {
            let exe = std::env::current_exe().map_err(|e| TroupeError::internal(e.to_string()))?;
            let app = exe.with_file_name(if cfg!(windows) { "troupe-app.exe" } else { "troupe-app" });
            if !app.exists() {
                return Err(TroupeError::unsupported(format!("desktop app not found at {}", app.display())));
            }
            std::process::Command::new(&app).spawn().map_err(|e| TroupeError::internal(e.to_string()))?;
            println!("troupe desktop: {}", app.display());
            Ok(())
        }
        Command::Doctor => {
            let (doctor_ctx, registry) = build_with(store.clone(), paths.clone(), settings.clone())?;
            let key_set = settings.api_key().map(|k| !k.is_empty()).unwrap_or(false);
            let checks = serde_json::json!([
                {"name": "openrouter key", "ok": key_set, "detail": if key_set { "OPENROUTER_API_KEY is set".to_string() } else { "OPENROUTER_API_KEY is not set; generation will fail".to_string() }},
                {"name": "store", "ok": true, "detail": paths.db().to_string_lossy().to_string()},
                {"name": "capabilities", "ok": !registry.is_empty(), "detail": format!("{} capabilities", registry.len())},
                {"name": "budget", "ok": true, "detail": format!("cap ${:.2}", settings.budget_cap_usd)},
                {"name": "video model", "ok": true, "detail": settings.video_model.clone()},
                {"name": "image model", "ok": true, "detail": settings.image_model.clone()},
                doctor_check_ffmpeg(),
                doctor_check_browser(&doctor_ctx),
            ]);
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({"ok": key_set, "troupe_home": paths.root, "checks": checks})).unwrap());
            } else {
                println!("troupe home: {}", paths.root.display());
                for c in checks.as_array().unwrap() {
                    println!("{} {} — {}", if c["ok"].as_bool().unwrap_or(false) { "ok  " } else { "FAIL" }, c["name"].as_str().unwrap_or(""), c["detail"].as_str().unwrap_or(""));
                }
            }
            Ok(())
        }
    }
}

fn doctor_check_ffmpeg() -> serde_json::Value {
    let ok = ffmpeg_ok();
    serde_json::json!({"name": "ffmpeg", "ok": ok, "detail": if ok { "found on PATH (rendering and clips need it)" } else { "not found on PATH; clip assembly and rendering will fail" }})
}

fn doctor_check_browser(ctx: &troupe_core::Ctx) -> serde_json::Value {
    let ok = troupe_browser::binary(ctx).is_some();
    serde_json::json!({"name": "agent-browser", "ok": ok, "detail": if ok { "found (browser.* capabilities available)" } else { "not found; browser.* capabilities will fail unsupported" }})
}

fn ffmpeg_ok() -> bool {
    std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn print_result(cli: &Cli, value: &serde_json::Value) {
    if cli.json {
        println!("{}", serde_json::to_string_pretty(value).unwrap());
        return;
    }
    if value.get("dry_run").and_then(|v| v.as_bool()) == Some(true) {
        if let Some(plan) = value.get("plan") {
            println!("PLAN: {}", plan.get("summary").and_then(|v| v.as_str()).unwrap_or(""));
            for step in plan.get("steps").and_then(|v| v.as_array()).cloned().unwrap_or_default() {
                println!("  - {}", step.as_str().unwrap_or(""));
            }
            if let Some(est) = plan.get("estimated_usd").and_then(|v| v.as_f64()) {
                println!("  estimated: ${est:.2}");
            }
        }
        return;
    }
    if let Some(outcome) = value.get("outcome") {
        println!("{}", outcome.get("summary").and_then(|v| v.as_str()).unwrap_or("ok"));
        if !outcome.get("data").map(|d| d.is_null()).unwrap_or(true) {
            println!("{}", serde_json::to_string_pretty(outcome.get("data").unwrap()).unwrap());
        }
    }
}

fn list_to_json(list: &[troupe_core::ApprovalRow]) -> serde_json::Value {
    serde_json::json!(list
        .iter()
        .map(|a| serde_json::json!({"token": a.token, "capability": a.capability, "state": a.state, "actor": a.actor, "plan": a.plan, "created_at": a.created_at}))
        .collect::<Vec<_>>())
}
