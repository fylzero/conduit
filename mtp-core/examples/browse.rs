//! List a folder on the first phone, optionally downloading one file.
//!
//!     cargo run -p mtp-core --example browse -- [FOLDER/PATH] [--get NAME DEST]

use std::fs::File;
use std::io::BufWriter;
use std::process::ExitCode;
use std::time::Instant;

use mtp_core::{Error, Object};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> mtp_core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (path, get) = match args.iter().position(|a| a == "--get") {
        Some(i) => (
            args[..i].first().cloned(),
            Some((args[i + 1].clone(), args[i + 2].clone())),
        ),
        None => (args.first().cloned(), None),
    };

    let devices = mtp_core::list_devices()?;
    let d = devices
        .first()
        .ok_or_else(|| Error::Protocol("no MTP device connected".into()))?;
    let mut phone = d.open()?;
    phone.open_session()?;
    let storage = phone
        .storages()?
        .into_iter()
        .next()
        .ok_or_else(|| Error::Protocol("no storage visible; unlock the phone".into()))?;

    // Walk the path one name at a time.
    let mut parent = None;
    for part in path
        .iter()
        .flat_map(|p| p.split('/'))
        .filter(|p| !p.is_empty())
    {
        let entries = phone.list(storage.id, parent)?;
        let folder = entries
            .iter()
            .find(|o| o.info.is_folder() && o.info.filename == part)
            .ok_or_else(|| Error::Protocol(format!("no folder named {part:?}")))?;
        parent = Some(folder.handle);
    }

    let started = Instant::now();
    let mut entries = phone.list(storage.id, parent)?;
    let elapsed = started.elapsed();
    entries.sort_by(|a, b| {
        (!a.info.is_folder(), a.info.filename.to_lowercase())
            .cmp(&(!b.info.is_folder(), b.info.filename.to_lowercase()))
    });
    for o in &entries {
        print_entry(o);
    }
    println!("{} entries in {:.2}s", entries.len(), elapsed.as_secs_f64());

    if let Some((name, dest)) = get {
        let o = entries
            .iter()
            .find(|o| !o.info.is_folder() && o.info.filename == name)
            .ok_or_else(|| Error::Protocol(format!("no file named {name:?}")))?;
        let mut out = BufWriter::new(File::create(&dest).map_err(Error::Io)?);
        let started = Instant::now();
        let n = phone.download(o.handle, o.info.size, &mut out, &mut |_| true)?;
        drop(out);
        let secs = started.elapsed().as_secs_f64();
        println!(
            "downloaded {n} bytes to {dest} in {secs:.2}s ({:.1} MB/s)",
            n as f64 / 1e6 / secs.max(1e-9)
        );
    }
    Ok(())
}

fn print_entry(o: &Object) {
    if o.info.is_folder() {
        println!(
            "  {:>12}  {:15}  {}/",
            "", o.info.date_modified, o.info.filename
        );
    } else {
        println!(
            "  {:>12}  {:15}  {}",
            o.info.size, o.info.date_modified, o.info.filename
        );
    }
}
