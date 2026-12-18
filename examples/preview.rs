//! Render real UI cells as JSON for visual review without entering a terminal.
use ratatui::{
    Terminal,
    backend::TestBackend,
    style::{Color, Modifier},
};
use serde_json::json;
use sweep::tui::{Appearance, InsightKind, InsightView, Phase, Ui};
fn color(value: Color) -> Option<String> {
    match value {
        Color::Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        Color::Indexed(i @ 16..=231) => {
            let level = |v: u8| [0, 95, 135, 175, 215, 255][v as usize];
            let i = i - 16;
            let (r, g, b) = (level(i / 36), level(i / 6 % 6), level(i % 6));
            Some(format!("#{r:02x}{g:02x}{b:02x}"))
        }
        Color::Indexed(i @ 232..) => {
            let v = 8 + (i - 232) * 10;
            Some(format!("#{v:02x}{v:02x}{v:02x}"))
        }
        Color::Black => Some("#000000".into()),
        _ => None,
    }
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let state = args.get(1).map(String::as_str).unwrap_or("caution");
    let appearance = if args.get(2).is_some_and(|s| s == "light") {
        Appearance::Light
    } else {
        Appearance::Dark
    };
    let width = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(90);
    let height = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(28);
    if state == "welcome" {
        // An optional sixth argument freezes the intro that many seconds in.
        let elapsed = args.get(5).and_then(|s| s.parse().ok());
        let level = args.get(6).and_then(|s| s.parse().ok()).unwrap_or(3);
        // A seventh argument of `whole` draws for a terminal whose blocks leave gaps.
        let exact = args.get(7).is_none_or(|s| s != "whole");
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|f| sweep::wizard::preview_welcome(f, appearance, level, exact, elapsed))
            .unwrap();
        return print(&terminal, state, appearance);
    }
    let phase = match state {
        "paste" => Phase::Paste { error: None },
        "loading" => Phase::Loading {
            source: "get.example.com/install.sh".into(),
        },
        _ => {
            let kind = match state {
                "clear" => InsightKind::Clear,
                "danger" => InsightKind::Danger,
                "manipulation" => InsightKind::Manipulation,
                "no-llm" => InsightKind::NoLlm,
                "failed" => InsightKind::AnalysisFailed,
                _ => InsightKind::Caution,
            };
            let message = match kind {
                InsightKind::NoLlm => "No LLM provider configured — no analysis to show.",
                InsightKind::AnalysisFailed => "Couldn't analyze: The provider timed out.",
                _ => "Downloads the latest release and installs the command-line tool.",
            };
            let analyzed = !matches!(kind, InsightKind::NoLlm | InsightKind::AnalysisFailed);
            Phase::Resolved(InsightView {
                kind,
                source: "get.example.com/install.sh".into(),
                message: message.into(),
                flags: if analyzed {
                    vec!["Executes a downloaded binary without verifying its checksum.".into()]
                } else {
                    vec![]
                },
                behaviors: if analyzed {
                    vec![
                        (
                            "Creates ~/.local/bin and updates the shell profile.".into(),
                            false,
                        ),
                        ("Copies the executable into /usr/local/bin.".into(), true),
                    ]
                } else {
                    vec![]
                },
            })
        }
    };
    let ui = Ui::new(phase, appearance, false);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| ui.render(frame)).unwrap();
    print(&terminal, state, appearance);
}
fn print(terminal: &Terminal<TestBackend>, state: &str, appearance: Appearance) {
    let (width, height) = (
        terminal.backend().buffer().area.width,
        terminal.backend().buffer().area.height,
    );
    let cells:Vec<_>=terminal.backend().buffer().content.iter().map(|c|json!({"text":c.symbol(),"fg":color(c.fg),"bg":color(c.bg),"reversed":c.modifier.contains(Modifier::REVERSED),"bold":c.modifier.contains(Modifier::BOLD)})).collect();
    println!(
        "{}",
        json!({"width":width,"height":height,"state":state,"appearance":if appearance==Appearance::Light{"light"}else{"dark"},"cells":cells})
    );
}
