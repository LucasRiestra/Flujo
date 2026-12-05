//! El ejecutor de verdad: cada fase es una llamada a Claude Code en modo
//! no interactivo (`claude -p`), con el modelo, el esfuerzo y los
//! permisos que diga su `PhaseDef`.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use crate::cli::Ctx;
use crate::executor::{Executor, Verdict};
use crate::flow::{Phase, PhaseDef};

pub struct ClaudeExecutor;

impl Executor for ClaudeExecutor {
    fn run(&mut self, def: &PhaseDef, ctx: &Ctx, feedback: Option<&str>) -> Verdict {
        let prompt = build_prompt(def, ctx, feedback);

        let mut cmd = Command::new(programa_claude());
        // El prompt va por stdin: es largo y multilínea, y Windows no admite
        // saltos de línea en los argumentos de un `.cmd`.
        cmd.current_dir(&ctx.proyecto)
            .arg("-p")
            .args(["--model", def.model.cli()])
            .args(["--effort", def.effort.cli()])
            .args(["--output-format", "text"]);

        if !def.fresh {
            // Sigue la conversación anterior en esta carpeta.
            cmd.arg("--continue");
        }

        // Los permisos salen de la configuración, no del prompt.
        // Aunque el modelo "quisiera" editar en Verify, no podría.
        if def.can_edit {
            cmd.args(["--permission-mode", "acceptEdits"])
                .args(["--allowedTools", "Read,Edit,Write,Glob,Grep"]);
        } else {
            cmd.args(["--allowedTools", "Read,Glob,Grep"])
                .args(["--disallowedTools", "Edit,Write,NotebookEdit,Bash"]);
        }

        let out = match lanzar(cmd, &prompt) {
            Ok(o) => o,
            Err(e) => return Verdict::fail(&format!("no se pudo lanzar `claude`: {e}")),
        };
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Verdict::fail(&format!("claude terminó con error: {}", err.trim()));
        }

        let texto = String::from_utf8_lossy(&out.stdout).to_string();
        let (cuerpo, veredicto) = split_verdict(&texto);

        // Las fases de documento guardan su resultado en .flujo/<cambio>/
        if let Some(nombre) = def.phase.artifact()
            && let Err(e) = ctx.write_artifact(nombre, &cuerpo)
        {
            return Verdict::fail(&format!("no se pudo guardar {nombre}: {e}"));
        }
        veredicto
    }
}

/// Nombre del ejecutable de Claude Code. En Windows, npm instala `claude.cmd`
/// y el instalador nativo `claude.exe`: buscamos cuál hay en el PATH.
fn programa_claude() -> PathBuf {
    if cfg!(windows) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let encontrado = std::env::split_paths(&path)
            .flat_map(|dir| [dir.join("claude.exe"), dir.join("claude.cmd")])
            .find(|p| p.is_file());
        if let Some(p) = encontrado {
            return p;
        }
    }
    PathBuf::from("claude")
}

/// Lanza el comando, le escribe `entrada` por stdin y espera a que termine.
fn lanzar(mut cmd: Command, entrada: &str) -> std::io::Result<Output> {
    let mut hijo = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // `take()` suelta stdin al terminar de escribir: así Claude recibe el EOF.
    if let Some(mut stdin) = hijo.stdin.take() {
        stdin.write_all(entrada.as_bytes())?;
    }
    hijo.wait_with_output()
}

// ---------------------------------------------------------------------------
// Prompts
// ---------------------------------------------------------------------------

/// Qué tiene que hacer cada fase. Aquí podrías pegar los SKILL.md de
/// gentle-ai (Gentleman Programming) para tener prompts más trabajados.
fn instrucciones(phase: Phase) -> &'static str {
    match phase {
        Phase::Propose => "Eres un analista. Escribe una PROPUESTA de cambio en markdown: \
            objetivo, por qué, alcance (qué entra y qué NO entra) y riesgos. \
            Explora el código si lo necesitas, pero no lo modifiques.",
        Phase::Spec => "Eres un analista. A partir de la propuesta, escribe la ESPECIFICACIÓN \
            en markdown: requisitos numerados y, para cada uno, escenarios \
            'Dado / Cuando / Entonces' que se puedan comprobar con tests.",
        Phase::Tasks => "Eres un planificador. Trocea la especificación en TAREAS pequeñas, \
            en markdown con checkboxes (- [ ]). Cada tarea debe poder implementarse \
            y probarse por separado. Indica qué requisito cubre cada una.",
        Phase::Apply => "Eres un desarrollador. Implementa las tareas siguiendo la especificación. \
            Escribe también los tests que prueben los escenarios. \
            Haz cambios pequeños y no toques nada fuera del alcance.",
        Phase::Verify => "Eres un revisor estricto. NO has escrito este código. \
            Comprueba el diff contra la especificación: ¿se cumple cada requisito? \
            ¿hay tests para cada escenario? ¿hay errores o cambios fuera de alcance? \
            Escribe un informe breve en markdown con lo que falta o está mal.",
    }
}

/// Qué documentos de fases anteriores lee cada fase.
fn entradas(phase: Phase) -> &'static [(&'static str, &'static str)] {
    match phase {
        Phase::Propose => &[],
        Phase::Spec => &[("Propuesta", "proposal.md")],
        Phase::Tasks => &[("Especificación", "spec.md")],
        Phase::Apply => &[("Especificación", "spec.md"), ("Tareas", "tasks.md")],
        Phase::Verify => &[("Especificación", "spec.md"), ("Tareas", "tasks.md")],
    }
}

const FORMATO_VEREDICTO: &str = "\n\n---\nIMPORTANTE: termina tu respuesta con UNA última línea \
exactamente con este formato:\n\
VEREDICTO: PASS | <resumen en una frase>\n\
o bien\n\
VEREDICTO: FAIL | <qué falla, concreto>\n";

fn build_prompt(def: &PhaseDef, ctx: &Ctx, feedback: Option<&str>) -> String {
    let mut p = String::from(instrucciones(def.phase));
    p.push_str(&format!("\n\n# Cambio: {}\nIdea original: {}\n", ctx.cambio, ctx.idea));

    for (titulo, archivo) in entradas(def.phase) {
        if let Some(contenido) = ctx.read_artifact(archivo) {
            p.push_str(&format!("\n## {titulo}\n{contenido}\n"));
        }
    }

    if def.phase == Phase::Verify {
        p.push_str(&format!("\n## Cambios en el código\n{}\n", git_cambios(ctx)));
    }

    if let Some(f) = feedback {
        p.push_str(&format!("\n## Fallo del intento anterior (corrígelo)\n{f}\n"));
    }

    p.push_str(FORMATO_VEREDICTO);
    p
}

/// El diff del proyecto + archivos nuevos (que `git diff` no enseña).
fn git_cambios(ctx: &Ctx) -> String {
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(&ctx.proyecto)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default()
    };
    let diff = git(&["diff"]);
    let nuevos = git(&["ls-files", "--others", "--exclude-standard"]);
    format!("```diff\n{diff}\n```\nArchivos nuevos (léelos si hace falta):\n{nuevos}")
}

/// Separa la respuesta del modelo en (documento, veredicto).
/// Busca la ÚLTIMA línea que empiece por "VEREDICTO:".
pub fn split_verdict(texto: &str) -> (String, Verdict) {
    let lineas: Vec<&str> = texto.lines().collect();
    let pos = lineas.iter().rposition(|l| l.trim_start().starts_with("VEREDICTO:"));

    let Some(i) = pos else {
        return (texto.to_string(), Verdict::fail("el modelo no devolvió una línea VEREDICTO"));
    };

    let cuerpo = lineas[..i].join("\n").trim_end().to_string();
    let resto = lineas[i].trim_start().trim_start_matches("VEREDICTO:").trim();
    let (estado, resumen) = resto.split_once('|').unwrap_or((resto, ""));
    let resumen = resumen.trim();

    let veredicto = match estado.trim().to_uppercase().as_str() {
        "PASS" => Verdict::ok(resumen),
        "FAIL" => Verdict::fail(resumen),
        otro => Verdict::fail(&format!("veredicto ilegible: {otro}")),
    };
    (cuerpo, veredicto)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_pass() {
        let (cuerpo, v) = split_verdict("# Spec\nbla\nVEREDICTO: PASS | todo claro");
        assert_eq!(cuerpo, "# Spec\nbla");
        assert_eq!(v, Verdict::ok("todo claro"));
    }

    #[test]
    fn lee_fail() {
        let (_, v) = split_verdict("informe\nVEREDICTO: FAIL | falta el test del caso vacío");
        assert!(!v.pass);
        assert_eq!(v.summary, "falta el test del caso vacío");
    }

    #[test]
    fn sin_veredicto_es_fallo() {
        let (_, v) = split_verdict("se me olvidó el formato");
        assert!(!v.pass);
    }
}
