//! El motor: una máquina de estados que recorre el flujo.
//!
//! La IA (o el mock) ejecuta cada fase. Pero QUÉ fase toca después
//! lo decide este código, nunca el modelo.

use crate::cli::Ctx;
use crate::executor::{run_tests, Executor, Verdict};
use crate::flow::{index_of, Gate, OnFail, Phase, PhaseDef};

/// Máximo de veces que una fase puede mandarnos "hacia atrás".
pub const REVIEW_CAP: u32 = 2;

/// Estado del motor. Todo lo que necesita para decidir el siguiente paso.
#[derive(Debug, Default)]
pub struct State {
    pub idx: usize,         // en qué fase del array estamos
    pub phase_attempt: u32, // intento dentro de la fase actual (0 = primero)
    pub review_round: u32,  // cuántas veces hemos vuelto atrás
    pub last_failure: Option<(Phase, String)>,
    pub steps: u32, // pasos totales ejecutados
}

/// Cómo terminó la ejecución.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Halted { code: u8, phase: Phase, reason: String },
}

pub const HALT_REPEATED: u8 = 4; // falló exactamente igual que la vez anterior
pub const HALT_EXHAUSTED: u8 = 5; // sin intentos ni rondas restantes

pub fn run(flow: &[PhaseDef], exec: &mut dyn Executor, ctx: &Ctx, verbose: bool) -> (Outcome, State) {
    let mut st = State::default();

    loop {
        // ¿Hemos pasado la última fase? Terminado.
        let Some(def) = flow.get(st.idx) else {
            return (Outcome::Done, st);
        };
        st.steps += 1;

        if verbose {
            println!(
                "▶ {:?}  (intento {}, ronda {}, {}/{}{}{})",
                def.phase,
                st.phase_attempt + 1,
                st.review_round,
                def.model.cli(),
                def.effort.cli(),
                if def.fresh { ", fresh" } else { "" },
                if def.can_edit { "" } else { ", solo lectura" },
            );
        }

        // 1. Ejecutar la fase, pasándole el último fallo como feedback.
        let feedback = st.last_failure.as_ref().map(|(_, s)| s.as_str());
        let mut verdict = exec.run(def, ctx, feedback);

        // 2. Gate: si la fase dice "ok" pero los tests fallan, mandan los tests.
        if verdict.pass && def.gate == Gate::Tests {
            verdict = run_tests(ctx);
        }

        if verbose {
            let icon = if verdict.pass { "  ✔" } else { "  ✘" };
            println!("{icon} {}\n", verdict.summary);
        }

        // 3. Si ha pasado, avanzamos.
        if verdict.pass {
            st.idx += 1;
            st.phase_attempt = 0;
            st.last_failure = None;
            continue;
        }

        // 4. Ha fallado: decidir qué hacer.
        let repeated = st.last_failure.as_ref() == Some(&(def.phase, verdict.summary.clone()));
        st.last_failure = Some((def.phase, verdict.summary.clone()));

        // Sin comodín `_`: si añades una variante a `OnFail` y no la
        // tratas aquí, el programa NO compila. Esa es la gracia de Rust.
        match def.on_fail {
            OnFail::RetrySelf if repeated => {
                return halt(st, HALT_REPEATED, def.phase, verdict);
            }
            OnFail::RetrySelf if st.phase_attempt + 1 < def.max_attempts => {
                st.phase_attempt += 1;
            }
            OnFail::RetrySelf => return halt(st, HALT_EXHAUSTED, def.phase, verdict),

            OnFail::Route(target) if st.review_round < REVIEW_CAP => {
                st.review_round += 1;
                st.phase_attempt = 0;
                st.idx = index_of(flow, target).expect("Route apunta a una fase que no está en el flujo");
            }
            OnFail::Route(_) => return halt(st, HALT_EXHAUSTED, def.phase, verdict),

            OnFail::Halt => return halt(st, HALT_EXHAUSTED, def.phase, verdict),
        }
    }
}

fn halt(st: State, code: u8, phase: Phase, verdict: Verdict) -> (Outcome, State) {
    (Outcome::Halted { code, phase, reason: verdict.summary }, st)
}

// ---------------------------------------------------------------------------
// Tests: cada escenario del motor, sin IA. Ejecuta `cargo test`.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::executor::{escenario, MockExecutor};
    use crate::flow::FLOW;

    fn correr(mut exec: MockExecutor) -> (Outcome, State) {
        run(FLOW, &mut exec, &Ctx::demo("exit 0"), false)
    }

    #[test]
    fn camino_feliz() {
        let (out, st) = correr(escenario("feliz").unwrap());
        assert_eq!(out, Outcome::Done);
        assert_eq!(st.steps, FLOW.len() as u32);
    }

    #[test]
    fn verify_falla_vuelve_a_apply_y_luego_pasa() {
        let (out, st) = correr(escenario("revision").unwrap());
        assert_eq!(out, Outcome::Done);
        assert_eq!(st.review_round, 1);
    }

    #[test]
    fn verify_falla_siempre_y_se_agota_el_cap() {
        let (out, st) = correr(escenario("atasco").unwrap());
        assert!(matches!(out, Outcome::Halted { code: HALT_EXHAUSTED, phase: Phase::Verify, .. }));
        assert_eq!(st.review_round, REVIEW_CAP);
    }

    #[test]
    fn mismo_fallo_dos_veces_para_en_seco() {
        let (out, _) = correr(escenario("repetido").unwrap());
        assert!(matches!(out, Outcome::Halted { code: HALT_REPEATED, phase: Phase::Apply, .. }));
    }

    #[test]
    fn spec_mala_para_y_avisa_al_humano() {
        let exec = MockExecutor::new().then(Phase::Spec, Verdict::fail("requisitos ambiguos"));
        let (out, _) = correr(exec);
        assert!(matches!(out, Outcome::Halted { phase: Phase::Spec, .. }));
    }

    #[test]
    fn tests_rojos_tumban_apply() {
        let mut exec = MockExecutor::new();
        let (out, _) = run(FLOW, &mut exec, &Ctx::demo("exit 1"), false);
        // "exit 1" siempre falla igual → a la segunda, parada por repetición.
        assert!(matches!(out, Outcome::Halted { code: HALT_REPEATED, phase: Phase::Apply, .. }));
    }
}
