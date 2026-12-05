mod claude;
mod cli;
mod executor;
mod flow;
mod harness;

use claude::ClaudeExecutor;
use executor::Executor;
use flow::FLOW;
use harness::{run, Outcome};

fn main() {
    // 1. Leer parámetros.
    let ctx = match cli::parse(std::env::args().skip(1)) {
        Ok(ctx) => ctx,
        Err(e) => {
            eprintln!("{e}\n\n{}", cli::USO);
            std::process::exit(2);
        }
    };

    // 2. Elegir quién ejecuta las fases: simulador o Claude de verdad.
    //    `Box<dyn Executor>`: "algo que implementa Executor", decidido en tiempo de ejecución.
    let mut exec: Box<dyn Executor> = match &ctx.mock {
        Some(nombre) => match executor::escenario(nombre) {
            Some(m) => Box::new(m),
            None => {
                eprintln!("Escenario desconocido: {nombre}\n\n{}", cli::USO);
                std::process::exit(2);
            }
        },
        None => Box::new(ClaudeExecutor),
    };

    println!("flujo · cambio \"{}\" en {}", ctx.cambio, ctx.proyecto.display());
    println!("idea: {}\n", ctx.idea);

    // 3. Arrancar el motor.
    let (outcome, st) = run(FLOW, exec.as_mut(), &ctx, true);

    // 4. Resultado.
    match outcome {
        Outcome::Done => {
            println!("✅ Flujo completado en {} pasos.", st.steps);
            if ctx.mock.is_none() {
                println!("   Documentos en {}", ctx.artifacts_dir().display());
                println!("   Revisa el diff con `git diff` antes de hacer commit.");
            }
        }
        Outcome::Halted { code, phase, reason } => {
            println!("⛔ Parado (código {code}) en {phase:?}:\n{reason}");
            println!("\n   Te toca a ti, humano.");
            std::process::exit(code as i32);
        }
    }
}
