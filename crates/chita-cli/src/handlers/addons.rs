use crate::error::{CliError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddonPricing {
    pub kind: String, // free | one_time | subscription
    pub label: String,
    pub price: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Addon {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub category: String,
    pub publisher: String,
    pub pricing: AddonPricing,
    pub capabilities: Vec<String>,
    pub featured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InstalledAddons {
    pub installed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewFinding {
    pub id: String,
    pub severity: String, // info|warning|critical
    pub kind: String,     // security|quality|style|performance
    pub title: String,
    pub summary: String,
    pub file: String,
    pub line: Option<usize>,
    pub suggestion: String,
    pub status: String, // open|applied|rejected|draft_pr
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewRun {
    pub id: String,
    pub addon_id: String,
    pub target: String,
    pub created_at: String,
    pub summary: String,
    pub findings: Vec<ReviewFinding>,
}

fn addons_path(repo_path: &Path) -> PathBuf { repo_path.join(".chita").join("addons.json") }
fn rukito_config_path(repo_path: &Path) -> PathBuf { repo_path.join(".chita").join("addons").join("rukito.json") }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RukitoConfig {
    pub provider: String,   // openai_compatible | anthropic | custom
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RukitoConfigPublic {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub has_api_key: bool,
    pub api_key_masked: Option<String>,
    pub enabled: bool,
}

pub fn load_rukito_config(repo_path: &Path) -> RukitoConfig {
    let p = rukito_config_path(repo_path);
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_rukito_config(repo_path: &Path, cfg: &RukitoConfig) -> Result<()> {
    let p = rukito_config_path(repo_path);
    if let Some(parent) = p.parent() { std::fs::create_dir_all(parent).map_err(CliError::Io)?; }
    std::fs::write(p, serde_json::to_string_pretty(cfg).map_err(|e| CliError::Generic{message:e.to_string()})?).map_err(CliError::Io)
}

pub fn mask_key(key: &str) -> Option<String> {
    let k = key.trim();
    if k.is_empty() { return None; }
    let n = k.chars().count();
    if n <= 8 { return Some("****".to_string()); }
    let tail: String = k.chars().skip(n-4).collect();
    Some(format!("****{}", tail))
}

pub fn to_public(cfg: &RukitoConfig) -> RukitoConfigPublic {
    RukitoConfigPublic {
        provider: cfg.provider.clone(),
        base_url: cfg.base_url.clone(),
        model: cfg.model.clone(),
        has_api_key: !cfg.api_key.trim().is_empty(),
        api_key_masked: mask_key(&cfg.api_key),
        enabled: cfg.enabled,
    }
}

pub fn catalog() -> Vec<Addon> {
    vec![
        Addon {
            id: "rukito-review".to_string(),
            name: "Rukito Review".to_string(),
            tagline: "Code review y security review local-first con acciones aplicables.".to_string(),
            description: "Analiza diffs y PRs, detecta riesgos de seguridad y calidad, explica el problema con referencia de código y propone acciones: Apply, Reject o Create draft PR. Diseñado para Chita (local/P2P), sin exponer tu código.".to_string(),
            category: "Code Review".to_string(),
            publisher: "Rukito".to_string(),
            pricing: AddonPricing { kind: "free".to_string(), label: "Gratis (MVP local)".to_string(), price: None },
            capabilities: vec![
                "Code review automático".to_string(),
                "Security review".to_string(),
                "Referencias a archivo/línea".to_string(),
                "Apply / Reject / Draft PR".to_string(),
                "Motor local (AI provider configurable)".to_string(),
            ],
            featured: true,
        },
        Addon {
            id: "sec-scan-pro".to_string(),
            name: "Sec Scan Pro".to_string(),
            tagline: "Escaneo de secretos y dependencias (próximamente).".to_string(),
            description: "Detección avanzada de secretos, licencias y vulnerabilidades. Addon de ejemplo para el marketplace.".to_string(),
            category: "Security".to_string(),
            publisher: "Chita Labs".to_string(),
            pricing: AddonPricing { kind: "subscription".to_string(), label: "Suscripción".to_string(), price: Some("$9/mes".to_string()) },
            capabilities: vec!["Secret scanning".to_string(), "Dependency audit".to_string()],
            featured: false,
        },
        Addon {
            id: "release-notes-ai".to_string(),
            name: "Release Notes AI".to_string(),
            tagline: "Genera notas de release desde commits (próximamente).".to_string(),
            description: "Convierte commits y PRs en notas de release claras. Addon de ejemplo.".to_string(),
            category: "Release".to_string(),
            publisher: "Chita Labs".to_string(),
            pricing: AddonPricing { kind: "one_time".to_string(), label: "Pago único".to_string(), price: Some("$19".to_string()) },
            capabilities: vec!["Release notes".to_string(), "Changelog".to_string()],
            featured: false,
        },
    ]
}

pub fn load_installed(repo_path: &Path) -> InstalledAddons {
    let p = addons_path(repo_path);
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_installed(repo_path: &Path, st: &InstalledAddons) -> Result<()> {
    let p = addons_path(repo_path);
    if let Some(parent) = p.parent() { std::fs::create_dir_all(parent).map_err(CliError::Io)?; }
    std::fs::write(p, serde_json::to_string_pretty(st).map_err(|e| CliError::Generic{message:e.to_string()})?).map_err(CliError::Io)
}

pub fn install_addon(repo_path: &Path, id: &str) -> Result<InstalledAddons> {
    let mut st = load_installed(repo_path);
    if !st.installed.iter().any(|x| x == id) { st.installed.push(id.to_string()); st.installed.sort(); }
    save_installed(repo_path, &st)?;
    Ok(st)
}

pub fn uninstall_addon(repo_path: &Path, id: &str) -> Result<InstalledAddons> {
    let mut st = load_installed(repo_path);
    st.installed.retain(|x| x != id);
    save_installed(repo_path, &st)?;
    Ok(st)
}

fn push_finding(findings: &mut Vec<ReviewFinding>, severity: &str, kind: &str, title: &str, summary: String, file: String, line: Option<usize>, suggestion: String) {
    let id = format!("f-{}-{}", findings.len() + 1, chrono::Utc::now().timestamp_millis());
    findings.push(ReviewFinding { id, severity: severity.to_string(), kind: kind.to_string(), title: title.to_string(), summary, file, line, suggestion, status: "open".to_string() });
}

fn scan_text(findings: &mut Vec<ReviewFinding>, file: &str, text: &str) {
    for (i, line) in text.lines().enumerate() {
        let ln = i + 1;
        let low = line.to_lowercase();
        if low.contains("todo") || low.contains("fixme") {
            push_finding(findings, "info", "quality", "TODO/FIXME pendiente", format!("Se encontró un marcador pendiente en `{}`:{}.", file, ln), file.to_string(), Some(ln), "Resuelve o convierte el TODO en un issue con contexto y criterio de cierre.".to_string());
        }
        if low.contains("unwrap()") || low.contains("expect(") {
            push_finding(findings, "warning", "quality", "Uso de unwrap/expect", format!("`{}`:{} usa unwrap/expect; puede romper en runtime.", file, ln), file.to_string(), Some(ln), "Maneja el error con `?`, `match` o un mensaje controlado en la capa correcta.".to_string());
        }
        if low.contains("console.log") {
            push_finding(findings, "info", "style", "console.log en código", format!("`{}`:{} contiene console.log.", file, ln), file.to_string(), Some(ln), "Elimina el log o reemplázalo por un logger con nivel.".to_string());
        }
        if (low.contains("password") || low.contains("secret") || low.contains("api_key") || low.contains("token")) && (line.contains('=') || line.contains(':')) && !low.contains("env") && !low.contains("example") {
            push_finding(findings, "critical", "security", "Posible secreto hardcodeado", format!("`{}`:{} parece contener una credencial/secreto en texto.", file, ln), file.to_string(), Some(ln), "Mueve el secreto a variables de entorno/secret manager y rota la credencial si fue expuesta.".to_string());
        }
        if low.contains("http://") {
            push_finding(findings, "warning", "security", "Uso de HTTP sin TLS", format!("`{}`:{} usa http://.", file, ln), file.to_string(), Some(ln), "Usa HTTPS para evitar exposición/modificación en tránsito.".to_string());
        }
        if low.contains("select ") && low.contains("+") && (low.contains("where") || low.contains("from")) {
            push_finding(findings, "critical", "security", "Posible SQL injection por concatenación", format!("`{}`:{} construye SQL por concatenación.", file, ln), file.to_string(), Some(ln), "Usa queries parametrizadas/prepared statements.".to_string());
        }
        if (low.contains("eval(") || low.contains("dangerouslysetinnerhtml") || low.contains("v-html") ) {
            push_finding(findings, "warning", "security", "Superficie XSS / ejecución dinámica", format!("`{}`:{} usa una API sensible (eval/v-html/innerHTML).", file, ln), file.to_string(), Some(ln), "Evita eval; si renderizas HTML, sanitiza con allowlist estricta antes de guardar y renderizar.".to_string());
        }
    }
}

fn worktree_change_path(c: &chita_storage::index::WorktreeChange) -> String {
    match c {
        chita_storage::index::WorktreeChange::Modified { path, .. } => path.clone(),
        chita_storage::index::WorktreeChange::Deleted { path, .. } => path.clone(),
        chita_storage::index::WorktreeChange::TypeChange { path, .. } => path.clone(),
    }
}

pub async fn run_review(repo: &chita_repository::Repository, target: &str) -> Result<ReviewRun> {
    // MVP: scan working tree changed files
    let index = repo.index();
    let mut scanner = chita_repository::status::FsWorktreeScanner::new(repo.path(), index.clone());
    scanner.scan().await.map_err(|e| CliError::Generic{message:e.to_string()})?;
    let wt = chita_repository::status::compute_status(index.clone(), &mut scanner).await.map_err(|e| CliError::Generic{message:e.to_string()})?;

    let mut files: Vec<String> = Vec::new();
    for c in &wt.staged { files.push(c.path.clone()); }
    for c in &wt.unstaged { files.push(worktree_change_path(c)); }
    for p in &wt.untracked { files.push(p.clone()); }
    files.sort(); files.dedup();

    // if no local changes, scan a small sample of tracked source files
    if files.is_empty() {
        for candidate in ["src/main.rs", "src/lib.rs", "apps/admin/src/App.vue", "crates/chita-cli/src/dashboard.rs"] {
            let p = repo.path().join(candidate);
            if p.exists() { files.push(candidate.to_string()); }
        }
    }

    run_review_for_files(repo, target, files)
}

pub fn run_review_for_files(repo: &chita_repository::Repository, target: &str, files: Vec<String>) -> Result<ReviewRun> {
    let mut findings: Vec<ReviewFinding> = Vec::new();
    let mut scanned = 0usize;
    for f in files.iter().take(30) {
        let full = repo.path().join(f);
        if let Ok(bytes) = std::fs::read(&full) {
            if bytes.len() > 300_000 { continue; }
            if let Ok(text) = String::from_utf8(bytes) {
                scan_text(&mut findings, f, &text);
                scanned += 1;
            }
        }
    }

    // de-dup by (file,line,title)
    let mut seen = std::collections::BTreeSet::new();
    findings.retain(|f| seen.insert((f.file.clone(), f.line, f.title.clone())));

    let critical = findings.iter().filter(|f| f.severity=="critical").count();
    let warning = findings.iter().filter(|f| f.severity=="warning").count();
    let info = findings.iter().filter(|f| f.severity=="info").count();
    let summary = format!("Rukito Review (motor local MVP) analizó {} archivo(s) en '{}': {} crítico(s), {} warning(s), {} info(s).", scanned, target, critical, warning, info);

    Ok(ReviewRun {
        id: format!("rev-{}", chrono::Utc::now().timestamp_millis()),
        addon_id: "rukito-review".to_string(),
        target: target.to_string(),
        created_at: chrono::Utc::now().to_rfc3339(),
        summary,
        findings,
    })
}
