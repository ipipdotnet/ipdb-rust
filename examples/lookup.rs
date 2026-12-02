use ipdb::City;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if !(3..=4).contains(&args.len()) {
        return Err("usage: cargo run --example lookup -- <file.ipdb> <IP> [language]".into());
    }
    let db = City::new(&args[1])?;
    let language = args.get(3).map(String::as_str).unwrap_or("CN");
    println!(
        "{}",
        serde_json::to_string_pretty(&db.find_map(&args[2], language)?)?
    );
    Ok(())
}
