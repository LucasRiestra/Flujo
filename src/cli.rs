//! Parámetros de línea de comandos y el "contexto" de una ejecución:
//! sobre qué proyecto trabajamos, qué cambio queremos y dónde se guardan
//! los documentos de cada fase.

use std::fs;
use std::path::PathBuf;

pub const USO: &str = "\
Uso:
  flujo --proyecto <ruta> --idea \"<qué quieres>\" [--cambio <nombre>] [--tests \"<comando>\"]
  flujo --mock <escenario>

Opciones:
  --proyecto   Carpeta del proyecto sobre el que trabajar (debe ser un repo git)
  --idea       Qué quieres conseguir, en una frase
  --cambio     Nombre corto del cambio (por defecto: \"cambio\")
  --tests      Comando de tests para el gate de Apply (por defecto: \"cargo test --quiet\")
  --mock       Simula las fases sin IA: feliz | revision | atasco | repetido

Ejemplo:
  cargo run -- --proyecto ../mi-app --cambio modo-oscuro --idea \"añadir modo oscuro\"";

/// Todo lo que el motor necesita saber de esta ejecución.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub proyecto: PathBuf,
    pub cambio: String,
    pub idea: String,
    pub tests: String,
    pub mock: Option<String>,
}

impl Ctx {
    /// Contexto mínimo para tests y demos.
    #[cfg(test)]
    pub fn demo(tests: &str) -> Self {
        Ctx {
            proyecto: PathBuf::from("."),
            cambio: "demo".into(),
            idea: "demo".into(),
            tests: tests.into(),
            mock: Some("feliz".into()),
        }
    }

    /// Carpeta donde se guardan los documentos: <proyecto>/.flujo/<cambio>/
    pub fn artifacts_dir(&self) -> PathBuf {
        self.proyecto.join(".flujo").join(&self.cambio)
    }

    pub fn read_artifact(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.artifacts_dir().join(name)).ok()
    }

    pub fn write_artifact(&self, name: &str, content: &str) -> std::io::Result<()> {
        fs::create_dir_all(self.artifacts_dir())?;
        fs::write(self.artifacts_dir().join(name), content)
    }
}

/// Lee los argumentos. Recibe un iterador (y no `std::env::args()`
/// directamente) para poder probarlo en tests.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Ctx, String> {
    let mut proyecto = None;
    let mut cambio = None;
    let mut idea = None;
    let mut tests = None;
    let mut mock = None;

    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        // Cada opción necesita un valor detrás: `--idea "algo"`.
        let mut valor = || it.next().ok_or(format!("falta el valor de {arg}"));
        match arg.as_str() {
            "--proyecto" => proyecto = Some(PathBuf::from(valor()?)),
            "--cambio" => cambio = Some(valor()?),
            "--idea" => idea = Some(valor()?),
            "--tests" => tests = Some(valor()?),
            "--mock" => mock = Some(valor()?),
            "-h" | "--help" => return Err("Ayuda".into()),
            otro => return Err(format!("opción desconocida: {otro}")),
        }
    }

    if mock.is_some() {
        // En modo simulado todo tiene valores por defecto inofensivos.
        return Ok(Ctx {
            proyecto: proyecto.unwrap_or_else(|| PathBuf::from(".")),
            cambio: cambio.unwrap_or_else(|| "demo".into()),
            idea: idea.unwrap_or_else(|| "demo".into()),
            // `exit 0` funciona tanto en `sh` como en `cmd.exe`.
            tests: tests.unwrap_or_else(|| "exit 0".into()),
            mock,
        });
    }

    let proyecto = proyecto.ok_or("falta --proyecto")?;
    if !proyecto.join(".git").exists() {
        return Err(format!("{} no es un repo git (hace falta para el diff de Verify)", proyecto.display()));
    }

    Ok(Ctx {
        proyecto,
        cambio: cambio.unwrap_or_else(|| "cambio".into()),
        idea: idea.ok_or("falta --idea")?,
        tests: tests.unwrap_or_else(|| "cargo test --quiet".into()),
        mock: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn modo_mock_no_necesita_mas() {
        let ctx = parse(args(&["--mock", "feliz"])).unwrap();
        assert_eq!(ctx.mock.as_deref(), Some("feliz"));
        assert_eq!(ctx.tests, "exit 0");
    }

    #[test]
    fn modo_real_exige_proyecto() {
        assert!(parse(args(&["--idea", "algo"])).is_err());
    }

    #[test]
    fn opcion_sin_valor_da_error() {
        assert!(parse(args(&["--mock"])).is_err());
    }
}
