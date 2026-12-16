//! MCP-launched native review editor entry point.

use std::path::PathBuf;

use clap::Parser;

mod editor_startup;
pub(crate) use editor_startup::ExitState;
pub(crate) const STANDALONE: bool = false;

#[derive(Debug, Parser)]
#[command(
    name = "fukidashi-editor",
    version,
    about = "Native egui QA editor for Fukidashi comic translations"
)]
struct Cli {
    /// Job directory containing `project.json` (and a `review.json` to write).
    job_dir: PathBuf,
    /// Review session id assigned by the MCP server.
    #[arg(long)]
    review_session_id: Option<String>,
    /// Review revision paired with `--review-session-id`.
    #[arg(long)]
    review_revision: Option<u64>,
    /// Lease reserved by the MCP parent and handed off to this process.
    #[arg(long)]
    editor_lease: Option<PathBuf>,
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    std::process::ExitCode::from(editor_startup::run_with_cli(
        cli.job_dir,
        cli.review_session_id,
        cli.review_revision,
        cli.editor_lease,
        None,
    ) as u8)
}

#[cfg(test)]
mod tests {
    use super::Cli;
    use clap::Parser;

    #[test]
    fn job_directory_remains_required_for_editor_options() {
        assert!(Cli::try_parse_from(["fukidashi-editor"]).is_err());
        assert!(
            Cli::try_parse_from(["fukidashi-editor", "--review-session-id", "session"]).is_err()
        );
        assert!(
            Cli::try_parse_from([
                "fukidashi-editor",
                "/tmp/job",
                "--review-session-id",
                "session"
            ])
            .is_ok()
        );
    }
}
