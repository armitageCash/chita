use crate::cli::{ActionsCommand, OutputFormat};
use crate::error::{CliError, Result};
use crate::output::format_output;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workflow {
    pub name: String,
    #[serde(default)]
    pub steps: Vec<WorkflowStep>, // legacy linear
    #[serde(default)]
    pub jobs: BTreeMap<String, WorkflowJob>, // DAG
    #[serde(default)]
    pub on: Vec<String>, // event triggers: push, pr.created, pr.merged, issue.created, ...
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStep {
    pub name: String,
    pub image: String,
    pub run: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowJob {
    #[serde(default)]
    pub name: Option<String>,
    pub image: String,
    pub run: String,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub secrets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionRun {
    pub id: String,
    pub workflow: String,
    pub status: String, // running|success|failed
    pub started_at: String,
    #[serde(default)]
    pub finished_at: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub triggered_by: Option<String>,
    #[serde(default)]
    pub current_step: Option<String>, // legacy / summary
    #[serde(default)]
    pub steps: Vec<StepResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepResult {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub status: String, // pending|running|success|failed|skipped|blocked
    #[serde(default)]
    pub exit_code: Option<i32>,
    pub log: String,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub finished_at: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub needs: Vec<String>,
}

#[derive(Debug, Clone)]
struct JobDef {
    id: String,
    name: String,
    image: String,
    run: String,
    needs: Vec<String>,
    env: BTreeMap<String, String>,
    secrets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ActionsSecrets {
    #[serde(default)]
    pub secrets: BTreeMap<String, String>,
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
}

fn workflows_dir(repo_path: &Path) -> PathBuf { repo_path.join(".chita").join("workflows") }
fn runs_dir(repo_path: &Path) -> PathBuf { repo_path.join(".chita").join("actions").join("runs") }
fn secrets_path(repo_path: &Path) -> PathBuf { repo_path.join(".chita").join("actions").join("secrets.toml") }
fn ensure_dir(p: &Path) -> Result<()> { std::fs::create_dir_all(p).map_err(CliError::Io)?; Ok(()) }

pub fn load_secrets(repo_path: &Path) -> Result<ActionsSecrets> {
    let p = secrets_path(repo_path);
    if !p.exists() { return Ok(ActionsSecrets::default()); }
    let content = std::fs::read_to_string(&p).map_err(CliError::Io)?;
    toml::from_str(&content).map_err(|e| CliError::Generic { message: format!("invalid secrets {}: {e}", p.display()) })
}

pub fn save_secrets(repo_path: &Path, secrets: &ActionsSecrets) -> Result<()> {
    let p = secrets_path(repo_path);
    if let Some(parent) = p.parent() { ensure_dir(parent)?; }
    let content = toml::to_string_pretty(secrets).map_err(|e| CliError::Generic { message: e.to_string() })?;
    std::fs::write(p, content).map_err(CliError::Io)?;
    Ok(())
}

fn mask_text(mut text: String, secrets: &ActionsSecrets) -> String {
    let mut values: Vec<String> = secrets.secrets.values().filter(|v| !v.is_empty()).cloned().collect();
    values.sort_by(|a,b| b.len().cmp(&a.len()));
    for v in values {
        text = text.replace(&v, "***");
    }
    text
}

fn sanitize_name(name: &str) -> Result<String> {
    let name = name.trim().trim_end_matches(".toml").trim_end_matches(".yml").trim_end_matches(".yaml");
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(CliError::Generic { message: format!("invalid workflow name: {name}") });
    }
    Ok(name.to_string())
}

fn read_workflow(repo_path: &Path, name: &str) -> Result<(String, Workflow)> {
    let safe = sanitize_name(name)?;
    let dir = workflows_dir(repo_path);
    let path_toml = dir.join(format!("{safe}.toml"));
    let path = if path_toml.exists() { path_toml } else { return Err(CliError::Generic { message: format!("workflow not found: {safe} (expected .chita/workflows/{safe}.toml)") }); };
    let content = std::fs::read_to_string(&path).map_err(CliError::Io)?;
    let wf: Workflow = toml::from_str(&content).map_err(|e| CliError::Generic { message: format!("invalid workflow {}: {e}", path.display()) })?;
    Ok((safe, wf))
}

pub fn list_workflows(repo_path: &Path) -> Result<Vec<String>> {
    let dir = workflows_dir(repo_path);
    if !dir.exists() { return Ok(Vec::new()); }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(CliError::Io)? {
        let entry = entry.map_err(CliError::Io)?;
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) == Some("toml") {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) { out.push(stem.to_string()); }
        }
    }
    out.sort(); out.dedup(); Ok(out)
}

pub fn delete_run(repo_path: &Path, run_id: &str) -> Result<()> {
    let path = runs_dir(repo_path).join(format!("{}.json", run_id));
    if path.exists() {
        std::fs::remove_file(path).map_err(CliError::Io)?;
    }
    Ok(())
}

pub fn list_runs(repo_path: &Path) -> Result<Vec<ActionRun>> {
    let dir = runs_dir(repo_path);
    if !dir.exists() { return Ok(Vec::new()); }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(CliError::Io)? {
        let entry = entry.map_err(CliError::Io)?;
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Ok(content) = std::fs::read_to_string(&p) {
                if let Ok(run) = serde_json::from_str::<ActionRun>(&content) { out.push(run); }
            }
        }
    }
    out.sort_by(|a,b| b.started_at.cmp(&a.started_at));
    Ok(out)
}

fn save_run(repo_path: &Path, run: &ActionRun) -> Result<()> {
    let dir = runs_dir(repo_path);
    ensure_dir(&dir)?;
    let path = dir.join(format!("{}.json", run.id));
    let json = serde_json::to_string_pretty(run).map_err(|e| CliError::Generic { message: e.to_string() })?;
    std::fs::write(path, json).map_err(CliError::Io)?;
    Ok(())
}

fn docker_command() -> Command {
    let mut cmd = Command::new("docker");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn docker_mount_path(path: &Path) -> String {
    let p = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut s = p.to_string_lossy().to_string();
    if let Some(stripped) = s.strip_prefix("\\\\?\\") { s = stripped.to_string(); }
    s.replace('\\', "/")
}

fn normalize_jobs(wf: &Workflow) -> Result<Vec<JobDef>> {
    if !wf.jobs.is_empty() {
        let mut out = Vec::new();
        for (id, job) in &wf.jobs {
            let name = job.name.clone().unwrap_or_else(|| id.clone());
            out.push(JobDef {
                id: id.clone(),
                name,
                image: job.image.clone(),
                run: job.run.clone(),
                needs: job.needs.clone(),
                env: job.env.clone(),
                secrets: job.secrets.clone(),
            });
        }
        // validate needs
        let ids: BTreeSet<String> = out.iter().map(|j| j.id.clone()).collect();
        for j in &out {
            for n in &j.needs {
                if !ids.contains(n) {
                    return Err(CliError::Generic { message: format!("job '{}' needs unknown job '{}'", j.id, n) });
                }
            }
        }
        return Ok(out);
    }
    // legacy steps -> linear DAG
    let mut out = Vec::new();
    let mut prev: Option<String> = None;
    for (i, s) in wf.steps.iter().enumerate() {
        let id = format!("step-{}", i + 1);
        let needs = prev.iter().cloned().collect::<Vec<_>>();
        out.push(JobDef {
            id: id.clone(),
            name: s.name.clone(),
            image: s.image.clone(),
            run: s.run.clone(),
            needs,
            env: BTreeMap::new(),
            secrets: Vec::new(),
        });
        prev = Some(id);
    }
    Ok(out)
}

pub fn create_run_record(repo_path: &Path, name: &str, triggered_by: Option<String>) -> Result<ActionRun> {
    let (safe, wf) = read_workflow(repo_path, name)?;
    let jobs = normalize_jobs(&wf)?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let started_at = chrono::Utc::now();
    let run = ActionRun {
        id: id.clone(),
        workflow: wf.name.clone().if_empty_then(safe.clone()),
        status: "running".to_string(),
        started_at: started_at.to_rfc3339(),
        finished_at: None,
        duration_ms: None,
        triggered_by,
        current_step: None,
        steps: jobs.iter().map(|j| StepResult {
            id: j.id.clone(),
            name: j.name.clone(),
            status: "pending".to_string(),
            exit_code: None,
            log: String::new(),
            started_at: None,
            finished_at: None,
            duration_ms: None,
            needs: j.needs.clone(),
        }).collect(),
    };
    save_run(repo_path, &run)?;
    Ok(run)
}

fn load_run(repo_path: &Path, run_id: &str) -> Result<ActionRun> {
    let path = runs_dir(repo_path).join(format!("{run_id}.json"));
    let content = std::fs::read_to_string(&path).map_err(CliError::Io)?;
    serde_json::from_str(&content).map_err(|e| CliError::Generic { message: e.to_string() })
}

fn run_one_job(repo_mount_str: &str, job: &JobDef, secrets_store: &ActionsSecrets) -> (i32, String) {
    let mut cmd = docker_command();
    cmd.arg("run").arg("--rm")
        .arg("-v").arg(format!("{}:/workspace", repo_mount_str))
        .arg("-w").arg("/workspace");
    // literal env vars
    for (k, v) in &job.env {
        cmd.arg("-e").arg(format!("{k}={v}"));
    }
    // secret env vars (resolved by name)
    for name in &job.secrets {
        match secrets_store.secrets.get(name) {
            Some(v) => { cmd.arg("-e").arg(format!("{name}={v}")); }
            None => {
                return (-1, format!("missing secret: {name} (define it in .chita/actions/secrets.toml [secrets])"));
            }
        }
    }
    cmd.arg(&job.image)
        .arg("sh").arg("-lc").arg(&job.run);
    match cmd.output() {
        Ok(out) => {
            let mut log = String::new();
            log.push_str(&String::from_utf8_lossy(&out.stdout));
            if !out.stderr.is_empty() {
                if !log.is_empty() { log.push_str("\n"); }
                log.push_str(&String::from_utf8_lossy(&out.stderr));
            }
            let log = mask_text(log, secrets_store);
            (out.status.code().unwrap_or(-1), log)
        }
        Err(e) => (-1, mask_text(format!("failed to execute docker: {e}"), secrets_store)),
    }
}

pub fn execute_run(repo_path: &Path, run_id: &str) -> Result<ActionRun> {
    let run = load_run(repo_path, run_id)?;
    let (safe, wf) = read_workflow(repo_path, &run.workflow).or_else(|_| {
        // fallback: try to find workflow by stored name as filename
        read_workflow(repo_path, &run.workflow)
    })?;
    let _ = safe;
    let jobs = normalize_jobs(&wf)?;
    let secrets_store = load_secrets(repo_path).unwrap_or_default();
    let started_at = chrono::DateTime::parse_from_rfc3339(&run.started_at)
        .map(|d| d.with_timezone(&chrono::Utc))
        .unwrap_or_else(|_| chrono::Utc::now());
    let repo_mount_str = docker_mount_path(repo_path);

    let state = Arc::new(Mutex::new(run));
    let jobs_by_id: BTreeMap<String, JobDef> = jobs.iter().cloned().map(|j| (j.id.clone(), j)).collect();
    let ids: Vec<String> = jobs.iter().map(|j| j.id.clone()).collect();

    loop {
        // mark blocked jobs whose deps failed
        {
            let mut st = state.lock().unwrap();
            let status_map: BTreeMap<String, String> = ids.iter().zip(st.steps.iter()).map(|(id, s)| (id.clone(), s.status.clone())).collect();
            let mut changed = false;
            for (id, job) in &jobs_by_id {
                if status_map.get(id).map(|s| s.as_str()) == Some("pending") {
                    let needs_failed = job.needs.iter().any(|n| status_map.get(n).map(|x| matches!(x.as_str(), "failed" | "skipped" | "blocked")).unwrap_or(false));
                    if needs_failed {
                        if let Some(step) = st.steps.iter_mut().find(|s| s.name == job.name && s.status == "pending") {
                            step.status = "blocked".to_string();
                            step.log = "blocked: dependency failed".to_string();
                            changed = true;
                        }
                    }
                }
            }
            if changed { save_run(repo_path, &st)?; }
        }

        // compute ready jobs
        let ready: Vec<String> = {
            let st = state.lock().unwrap();
            let status_map: BTreeMap<String, String> = ids.iter().zip(st.steps.iter()).map(|(id, s)| (id.clone(), s.status.clone())).collect();
            let mut ready = Vec::new();
            for (id, job) in &jobs_by_id {
                let s = status_map.get(id).cloned().unwrap_or_else(|| "pending".to_string());
                if s == "pending" {
                    let needs_ok = job.needs.iter().all(|n| status_map.get(n).map(|x| x == "success").unwrap_or(false));
                    let needs_failed = job.needs.iter().any(|n| status_map.get(n).map(|x| matches!(x.as_str(), "failed" | "skipped" | "blocked")).unwrap_or(false));
                    if needs_ok && !needs_failed { ready.push(id.clone()); }
                }
            }
            ready
        };

        if ready.is_empty() {
            // mark blocked for pending with failed deps already handled above; check done
            let st = state.lock().unwrap();
            let any_running = st.steps.iter().any(|s| s.status == "running");
            let any_pending = st.steps.iter().any(|s| s.status == "pending");
            drop(st);
            if !any_running && !any_pending { break; }
            if !any_running && any_pending {
                // deadlock (cycle) -> mark blocked
                let mut st2 = state.lock().unwrap();
                for s in &mut st2.steps { if s.status == "pending" { s.status = "blocked".to_string(); s.log = "blocked: unmet dependencies".to_string(); } }
                save_run(repo_path, &st2)?;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
            continue;
        }

        // mark ready as running
        {
            let mut st = state.lock().unwrap();
            for id in &ready {
                if let Some(job) = jobs_by_id.get(id) {
                    if let Some(step) = st.steps.iter_mut().find(|s| s.name == job.name && s.status == "pending") {
                        step.status = "running".to_string();
                        step.started_at = Some(chrono::Utc::now().to_rfc3339());
                        step.log = String::new();
                    }
                }
            }
            st.current_step = Some(ready.join(","));
            save_run(repo_path, &st)?;
        }

        // execute ready jobs in parallel
        let mut handles = Vec::new();
        for id in ready {
            let job = jobs_by_id.get(&id).cloned().unwrap();
            let mount = repo_mount_str.clone();
            let secrets = secrets_store.clone();
            handles.push(std::thread::spawn(move || {
                let started = chrono::Utc::now();
                let (code, log) = run_one_job(&mount, &job, &secrets);
                let finished = chrono::Utc::now();
                (job.id, job.name, code, log, started, finished)
            }));
        }
        for h in handles {
            if let Ok((_, name, code, log, started, finished)) = h.join() {
                let mut st = state.lock().unwrap();
                if let Some(step) = st.steps.iter_mut().find(|s| s.name == name && s.status == "running") {
                    let ok = code == 0;
                    step.status = if ok { "success".to_string() } else { "failed".to_string() };
                    step.exit_code = Some(code);
                    step.log = log;
                    step.finished_at = Some(finished.to_rfc3339());
                    step.duration_ms = Some((finished - started).num_milliseconds().max(0) as u64);
                }
                save_run(repo_path, &st)?;
            }
        }
        // loop will mark blocked deps
        // also mark blocked for jobs whose deps failed
        let mut st = state.lock().unwrap();
        let status_map: BTreeMap<String, String> = ids.iter().zip(st.steps.iter()).map(|(id, s)| (id.clone(), s.status.clone())).collect();
        let mut changed = false;
        for (id, job) in &jobs_by_id {
            if status_map.get(id).map(|s| s.as_str()) == Some("pending") {
                let needs_failed = job.needs.iter().any(|n| status_map.get(n).map(|x| matches!(x.as_str(), "failed" | "skipped" | "blocked")).unwrap_or(false));
                if needs_failed {
                    if let Some(step) = st.steps.iter_mut().find(|s| s.name == job.name && s.status == "pending") {
                        step.status = "blocked".to_string();
                        step.log = "blocked: dependency failed".to_string();
                        changed = true;
                    }
                }
            }
        }
        if changed { save_run(repo_path, &st)?; }
    }

    let mut st = state.lock().unwrap();
    let finished = chrono::Utc::now();
    let all_ok = st.steps.iter().all(|s| s.status == "success");
    st.status = if all_ok { "success".to_string() } else { "failed".to_string() };
    st.current_step = None;
    st.finished_at = Some(finished.to_rfc3339());
    st.duration_ms = Some((finished - started_at).num_milliseconds().max(0) as u64);
    save_run(repo_path, &st)?;
    Ok(st.clone())
}

pub fn run_workflow(repo_path: &Path, name: &str, triggered_by: Option<String>) -> Result<ActionRun> {
    let run = create_run_record(repo_path, name, triggered_by)?;
    execute_run(repo_path, &run.id)
}

pub fn trigger_workflows_for_event(repo_path: &Path, event_kind: &str, actor: Option<String>) {
    let Ok(workflows) = list_workflows(repo_path) else { return; };
    for name in workflows {
        let Ok((_safe, wf)) = read_workflow(repo_path, &name) else { continue; };
        let matches = wf.on.iter().any(|t| t == event_kind || t == "*");
        if !matches { continue; }
        let repo = repo_path.to_path_buf();
        let actor2 = actor.clone();
        let wf_name = name.clone();
        std::thread::spawn(move || {
            let _ = run_workflow(&repo, &wf_name, actor2);
        });
    }
}

pub fn get_workflow_content(repo_path: &Path, name: &str) -> Result<String> {
    let safe = sanitize_name(name)?;
    let path = workflows_dir(repo_path).join(format!("{safe}.toml"));
    std::fs::read_to_string(&path).map_err(CliError::Io)
}

pub fn save_workflow_content(repo_path: &Path, name: &str, content: &str) -> Result<()> {
    let safe = sanitize_name(name)?;
    // validate
    let _wf: Workflow = toml::from_str(content).map_err(|e| CliError::Generic { message: format!("invalid workflow: {e}") })?;
    let dir = workflows_dir(repo_path);
    ensure_dir(&dir)?;
    std::fs::write(dir.join(format!("{safe}.toml")), content).map_err(CliError::Io)
}

#[derive(Debug, Clone, Serialize)]
pub struct RunnerHealth {
    pub docker_available: bool,
    pub docker_version: Option<String>,
    pub docker_error: Option<String>,
    pub runner: String,
    pub runner_status: String,
}

pub fn runner_health() -> RunnerHealth {
    let output = docker_command()
        .arg("version")
        .arg("--format")
        .arg("{{.Server.Version}}")
        .output();
    match output {
        Ok(out) if out.status.success() => {
            let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
            RunnerHealth {
                docker_available: true,
                docker_version: if v.is_empty() { None } else { Some(v) },
                docker_error: None,
                runner: "local-docker".to_string(),
                runner_status: "ready".to_string(),
            }
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let err2 = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let msg = if !err.is_empty() { err } else { err2 };
            RunnerHealth {
                docker_available: false,
                docker_version: None,
                docker_error: Some(if msg.is_empty() { "docker no disponible".to_string() } else { msg.lines().next().unwrap_or(&msg).to_string() }),
                runner: "local-docker".to_string(),
                runner_status: "offline".to_string(),
            }
        }
        Err(e) => RunnerHealth {
            docker_available: false,
            docker_version: None,
            docker_error: Some(format!("docker no encontrado: {e}")),
            runner: "local-docker".to_string(),
            runner_status: "offline".to_string(),
        },
    }
}

pub fn rerun_job(repo_path: &Path, run_id: &str, job_name: &str, triggered_by: Option<String>) -> Result<ActionRun> {
    let old = load_run(repo_path, run_id)?;
    let (_safe, wf) = read_workflow(repo_path, &old.workflow)?;
    let jobs = normalize_jobs(&wf)?;
    let job = jobs.into_iter().find(|j| j.name == job_name || j.id == job_name)
        .ok_or_else(|| CliError::Generic { message: format!("job not found: {job_name}") })?;

    let id = uuid::Uuid::new_v4().simple().to_string();
    let started_at = chrono::Utc::now();
    let mut run = ActionRun {
        id: id.clone(),
        workflow: old.workflow.clone(),
        status: "running".to_string(),
        started_at: started_at.to_rfc3339(),
        finished_at: None,
        duration_ms: None,
        triggered_by,
        current_step: Some(job.name.clone()),
        steps: vec![StepResult { id: job.id.clone(), name: job.name.clone(), status: "running".to_string(), exit_code: None, log: String::new(), started_at: Some(started_at.to_rfc3339()), finished_at: None, duration_ms: None, needs: vec![] }],
    };
    save_run(repo_path, &run)?;

    let mount = docker_mount_path(repo_path);
    let secrets_store = load_secrets(repo_path).unwrap_or_default();
    let step_started = chrono::Utc::now();
    let (code, log) = run_one_job(&mount, &job, &secrets_store);
    let finished = chrono::Utc::now();
    let ok = code == 0;
    if let Some(s) = run.steps.get_mut(0) {
        s.status = if ok { "success".to_string() } else { "failed".to_string() };
        s.exit_code = Some(code);
        s.log = log;
        s.finished_at = Some(finished.to_rfc3339());
        s.duration_ms = Some((finished - step_started).num_milliseconds().max(0) as u64);
    }
    run.status = if ok { "success".to_string() } else { "failed".to_string() };
    run.current_step = None;
    run.finished_at = Some(finished.to_rfc3339());
    run.duration_ms = Some((finished - started_at).num_milliseconds().max(0) as u64);
    save_run(repo_path, &run)?;
    Ok(run)
}

trait IfEmpty { fn if_empty_then(self, other: String) -> String; }
impl IfEmpty for String { fn if_empty_then(self, other: String) -> String { if self.trim().is_empty() { other } else { self } } }

pub async fn cmd_actions_async(command: ActionsCommand, repo_path: &Path, format: OutputFormat) -> Result<String> {
    match command {
        ActionsCommand::List => format_output(&list_workflows(repo_path)?, format),
        ActionsCommand::Runs => format_output(&list_runs(repo_path)?, format),
        ActionsCommand::Run { workflow } => format_output(&run_workflow(repo_path, &workflow, Some("cli".to_string()))?, format),
    }
}
