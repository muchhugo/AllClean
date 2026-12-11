//! Small command line tool around the engine, handy for testing on any system.
//!
//!   allclean scan [--pt|--es] [--home DIR]   prints what could be cleaned
//!   allclean scan --json                     prints the raw result
//!   allclean defaults                        prints the default rules
//!
//! It never moves or deletes anything.

use allclean_engine::{Lang, ScanRequest, catalog, scan};

fn human(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1000.0 && i < units.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    format!("{v:.1} {}", units[i])
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let lang = if args.iter().any(|a| a == "--pt") {
        Lang::Pt
    } else if args.iter().any(|a| a == "--es") {
        Lang::Es
    } else {
        Lang::En
    };
    match args.first().map(String::as_str) {
        Some("scan") => {
            let mut req = ScanRequest {
                lang,
                rules: catalog::default_rules(lang),
                ..ScanRequest::default()
            };
            if let Some(i) = args.iter().position(|a| a == "--home") {
                req.home = args.get(i + 1).cloned();
            }
            let mut progress = |p: &str| eprintln!("… {p}");
            let result = scan(&req, &mut progress);
            if args.iter().any(|a| a == "--json") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&result).unwrap_or_default()
                );
                return;
            }
            let total: u64 = result.items.iter().map(|i| i.size).sum();
            for item in &result.items {
                println!(
                    "{:>10}  {:<9} {:<10} {}  ({})",
                    human(item.size),
                    format!("{:?}", item.category),
                    item.tag,
                    item.name,
                    item.path
                );
            }
            println!("\n{} items, {} in total", result.items.len(), human(total));
        }
        Some("defaults") => {
            let d = allclean_engine::Defaults {
                rules: catalog::default_rules(lang),
                dev_roots: catalog::default_dev_roots(),
            };
            println!("{}", serde_json::to_string_pretty(&d).unwrap_or_default());
        }
        _ => {
            eprintln!("usage: allclean scan [--pt|--es] [--json] [--home DIR] | allclean defaults")
        }
    }
}
