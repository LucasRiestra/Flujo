//! El flujo es un array, no un prompt.
//!
//! Aquí solo hay DATOS: qué fases existen y cómo se configura cada una.
//! No hay lógica de ejecución (eso vive en `harness.rs`).

/// Las fases posibles. Inspiradas en el SDD de Gentleman Programming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    Propose, // qué queremos cambiar y por qué
    Spec,    // requisitos y escenarios
    Tasks,   // trocear en tareas pequeñas
    Apply,   // implementar
    Verify,  // revisar contra la spec
}

impl Phase {
    /// Documento que produce cada fase (dentro de `.flujo/<cambio>/`).
    /// Apply no produce documento: produce código.
    pub fn artifact(self) -> Option<&'static str> {
        match self {
            Phase::Propose => Some("proposal.md"),
            Phase::Spec => Some("spec.md"),
            Phase::Tasks => Some("tasks.md"),
            Phase::Apply => None,
            Phase::Verify => Some("verify.md"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Haiku,
    Sonnet,
    Opus,
}

impl Model {
    /// Nombre que entiende `claude --model`.
    pub fn cli(self) -> &'static str {
        match self {
            Model::Haiku => "haiku",
            Model::Sonnet => "sonnet",
            Model::Opus => "opus",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
}

impl Effort {
    /// Valor que entiende `claude --effort`.
    pub fn cli(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
        }
    }
}

/// Cómo se decide si una fase ha ido bien.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// Lo decide el propio paso (su veredicto).
    Auto,
    /// Además del veredicto, deben pasar los tests del proyecto
    /// (el comando de `--tests`). Es un gate DETERMINISTA: no depende de la IA.
    Tests,
}

/// Qué hacer si la fase falla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnFail {
    /// Repetir la misma fase (hasta `max_attempts`).
    RetrySelf,
    /// Volver a otra fase (ej: Verify falla -> volver a Apply).
    Route(Phase),
    /// Parar y avisar al humano.
    Halt,
}

/// Configuración completa de una fase. Fíjate: todo son datos.
#[derive(Debug, Clone, Copy)]
pub struct PhaseDef {
    pub phase: Phase,
    pub model: Model,
    pub effort: Effort,
    pub gate: Gate,
    pub on_fail: OnFail,
    pub max_attempts: u32,
    /// true = sesión nueva, sin ver la conversación de la fase anterior.
    /// false = continúa la conversación anterior (`claude --continue`).
    pub fresh: bool,
    /// false = solo puede leer y opinar, no tocar código (el "checker").
    pub can_edit: bool,
}

/// EL FLUJO. Cambia este array y cambias el proceso, sin tocar el motor.
pub const FLOW: &[PhaseDef] = &[
    PhaseDef {
        phase: Phase::Propose,
        model: Model::Sonnet,
        effort: Effort::Medium,
        gate: Gate::Auto,
        on_fail: OnFail::RetrySelf,
        max_attempts: 2,
        fresh: true,
        can_edit: false,
    },
    PhaseDef {
        phase: Phase::Spec,
        model: Model::Sonnet,
        effort: Effort::Medium,
        gate: Gate::Auto,
        // Si la spec sale mal, mejor que la mire un humano antes de seguir.
        on_fail: OnFail::Halt,
        max_attempts: 1,
        fresh: false,
        can_edit: false,
    },
    PhaseDef {
        phase: Phase::Tasks,
        model: Model::Haiku,
        effort: Effort::Low,
        gate: Gate::Auto,
        on_fail: OnFail::RetrySelf,
        max_attempts: 2,
        fresh: false,
        can_edit: false,
    },
    PhaseDef {
        phase: Phase::Apply,
        model: Model::Sonnet,
        effort: Effort::High,
        gate: Gate::Tests,
        on_fail: OnFail::RetrySelf,
        max_attempts: 3,
        fresh: true,
        can_edit: true, // la única fase que toca código
    },
    PhaseDef {
        phase: Phase::Verify,
        model: Model::Opus,
        effort: Effort::High,
        gate: Gate::Auto,
        on_fail: OnFail::Route(Phase::Apply),
        max_attempts: 1,
        fresh: true,     // no ve las excusas del implementador
        can_edit: false, // solo juzga
    },
];

/// Posición de una fase dentro del flujo.
pub fn index_of(flow: &[PhaseDef], phase: Phase) -> Option<usize> {
    flow.iter().position(|d| d.phase == phase)
}
