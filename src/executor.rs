//! Quién HACE el trabajo de cada fase.
//!
//! El motor no sabe si detrás hay una IA o un simulador: solo conoce el
//! trait `Executor`. Así puedes probar el motor sin gastar ni un token.

use std::collections::{HashMap, VecDeque};
use std::process::Command;

use crate::cli::Ctx;
use crate::flow::{Phase, PhaseDef};

/// Resultado de ejecutar una fase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub pass: bool,
    pub summary: String,
}

impl Verdict {
    pub fn ok(summary: &str) -> Self {
        Verdict { pass: true, summary: summary.to_string() }
    }
    pub fn fail(summary: &str) -> Self {
        Verdict { pass: false, summary: summary.to_string() }
    }
}

/// Cualquier cosa capaz de ejecutar una fase.
///
/// `feedback` es el motivo del último fallo, si lo hay. Así, cuando Verify
/// rechaza y volvemos a Apply, Apply sabe QUÉ tiene que corregir.
pub trait Executor {
    fn run(&mut self, def: &PhaseDef, ctx: &Ctx, feedback: Option<&str>) -> Verdict;
}

/// Ejecutor de mentira con un "guion": para cada fase, una cola de
/// veredictos. Cuando la cola se vacía, la fase pasa.
#[derive(Default)]
pub struct MockExecutor {
    script: HashMap<Phase, VecDeque<Verdict>>,
}

impl MockExecutor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Encola un veredicto para la próxima vez que se ejecute `phase`.
    /// Devuelve `self` para poder encadenar: `.then(..).then(..)`.
    pub fn then(mut self, phase: Phase, verdict: Verdict) -> Self {
        self.script.entry(phase).or_default().push_back(verdict);
        self
    }
}

impl Executor for MockExecutor {
    fn run(&mut self, def: &PhaseDef, _ctx: &Ctx, _feedback: Option<&str>) -> Verdict {
        self.script
            .get_mut(&def.phase)
            .and_then(|cola| cola.pop_front())
            .unwrap_or_else(|| Verdict::ok("ok (simulado)"))
    }
}

/// Escenarios de demo para `--mock <nombre>`.
pub fn escenario(nombre: &str) -> Option<MockExecutor> {
    let m = MockExecutor::new();
    Some(match nombre {
        "feliz" => m,
        "revision" => m.then(Phase::Verify, Verdict::fail("no cubre el caso de lista vacía")),
        "atasco" => m
            .then(Phase::Verify, Verdict::fail("falta validación"))
            .then(Phase::Verify, Verdict::fail("sigue faltando validación"))
            .then(Phase::Verify, Verdict::fail("los tests no prueban nada")),
        "repetido" => m
            .then(Phase::Apply, Verdict::fail("no compila: tipo incorrecto"))
            .then(Phase::Apply, Verdict::fail("no compila: tipo incorrecto")),
        _ => return None,
    })
}

/// Prepara `cmd` para la shell del sistema: `cmd.exe` en Windows.
#[cfg(windows)]
fn shell(cmd: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new("cmd");
    // `raw_arg`: cmd.exe tiene sus propias reglas de comillas, no las de Rust.
    c.raw_arg(format!("/S /C \"{cmd}\""));
    c
}

/// Prepara `cmd` para la shell del sistema: `sh` en Linux y macOS.
#[cfg(not(windows))]
fn shell(cmd: &str) -> Command {
    let mut c = Command::new("sh");
    c.arg("-c").arg(cmd);
    c
}

/// Gate determinista: ejecuta el comando de tests dentro del proyecto.
pub fn run_tests(ctx: &Ctx) -> Verdict {
    let cmd = &ctx.tests;
    // `.output()` captura stdout/stderr en vez de soltarlos por pantalla.
    match shell(cmd).current_dir(&ctx.proyecto).output() {
        Ok(out) if out.status.success() => Verdict::ok(&format!("`{cmd}` pasó")),
        Ok(out) => {
            // Guardamos las últimas líneas del error: es el feedback que
            // recibirá Apply en el siguiente intento.
            let err = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let todo = format!("{stdout}\n{err}");
            let cola: Vec<&str> = todo.lines().rev().take(15).collect();
            let cola: Vec<&str> = cola.into_iter().rev().collect();
            Verdict::fail(&format!("`{cmd}` falló ({}):\n{}", out.status, cola.join("\n")))
        }
        Err(e) => Verdict::fail(&format!("no se pudo ejecutar `{cmd}`: {e}")),
    }
}
