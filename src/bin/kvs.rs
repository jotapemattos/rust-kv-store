use clap::{Parser, Subcommand};
use kvs::{KvStore, KvsError, Result};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Set the value of a string key to a string
    Set { key: String, value: String },
    /// Get the string value of a given string key
    Get { key: String },
    /// Remove a given key
    Rm { key: String },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Set { key, value } => {
            let mut store = KvStore::open(std::env::current_dir()?)?;
            store.set(key, value)?;
        }
        Commands::Get { key } => {
            let mut store = KvStore::open(std::env::current_dir()?)?;
            match store.get(key)? {
                Some(value) => println!("{}", value),
                None => println!("Key not found"),
            }
        }
        Commands::Rm { key } => {
            let mut store = KvStore::open(std::env::current_dir()?)?;
            match store.remove(key) {
                Ok(()) => {}
                Err(KvsError::KeyNotFound) => {
                    println!("Key not found");
                    std::process::exit(1);
                }
                Err(e) => return Err(e),
            }
        }
    }

    Ok(())
}
