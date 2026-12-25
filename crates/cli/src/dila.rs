//! The public folder of the DILA: one full stock, then one archive a day.

use std::error::Error;
use std::io::{BufReader, Read};
use std::process::{Child, ChildStdout, Command, Stdio};

use flate2::read::GzDecoder;

pub const FOLDER: &str = "https://echanges.dila.gouv.fr/OPENDATA/LEGI/";

/// An archive of the folder. `stamp` ("20261224-221423") sorts by date.
#[derive(Clone, Debug)]
pub struct Archive {
    pub name: String,
    pub stamp: String,
}

pub struct Listing {
    pub stock: Archive,
    /// Daily archives published after the stock, oldest first.
    pub daily: Vec<Archive>,
}

pub fn list() -> Result<Listing, Box<dyn Error>> {
    let output = curl(FOLDER).output()?;
    if !output.status.success() {
        return Err(format!("cannot list {FOLDER}").into());
    }
    parse_listing(&String::from_utf8_lossy(&output.stdout))
}

fn parse_listing(page: &str) -> Result<Listing, Box<dyn Error>> {
    let mut stocks = Vec::new();
    let mut daily = Vec::new();
    for link in page.split("href=\"").skip(1) {
        let name = link.split('"').next().unwrap_or_default();
        let Some(stem) = name.strip_suffix(".tar.gz") else { continue };
        if let Some(stamp) = stem.strip_prefix("Freemium_legi_global_") {
            stocks.push(Archive { name: name.into(), stamp: stamp.into() });
        } else if let Some(stamp) = stem.strip_prefix("LEGI_") {
            daily.push(Archive { name: name.into(), stamp: stamp.into() });
        }
    }
    stocks.sort_by(|a, b| a.stamp.cmp(&b.stamp));
    let stock = stocks.pop().ok_or("no full stock in the folder")?;
    daily.retain(|a| a.stamp > stock.stamp);
    daily.sort_by(|a, b| a.stamp.cmp(&b.stamp));
    Ok(Listing { stock, daily })
}

/// An archive read while it downloads: nothing is written to disk. A cut connection is taken up
/// again where it stopped, as many times as it takes for a gigabyte to pass.
pub struct Download {
    url: String,
    child: Child,
    out: ChildStdout,
    received: u64,
    attempts: u32,
}

pub fn open(archive: &Archive) -> Result<GzDecoder<BufReader<Download>>, Box<dyn Error>> {
    let url = format!("{FOLDER}{}", archive.name);
    let (child, out) = start(&url, 0)?;
    let download = Download { url, child, out, received: 0, attempts: 0 };
    Ok(GzDecoder::new(BufReader::with_capacity(1 << 20, download)))
}

fn start(url: &str, from: u64) -> std::io::Result<(Child, ChildStdout)> {
    let mut child = curl(url).args(["--continue-at", &from.to_string()]).stdout(Stdio::piped()).spawn()?;
    let out = child.stdout.take().expect("the output was asked for");
    Ok((child, out))
}

impl Read for Download {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let n = self.out.read(buf)?;
            self.received += n as u64;
            if n > 0 || self.child.wait()?.success() {
                return Ok(n);
            }
            self.attempts += 1;
            if self.attempts > 20 {
                return Err(std::io::Error::other(format!("{} keeps breaking off", self.url)));
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
            (self.child, self.out) = start(&self.url, self.received)?;
        }
    }
}

fn curl(url: &str) -> Command {
    let mut command = Command::new("curl");
    command.args(["--fail", "--silent", "--show-error", "--location"]);
    // Give up on a stalled connection rather than wait for ever.
    command.args(["--connect-timeout", "30", "--speed-limit", "1000", "--speed-time", "60", url]);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_follows_the_last_stock() {
        let page = r#"<a href="Freemium_legi_global_20260101-140000.tar.gz">x</a>
            <a href="LEGI_20261108-120000.tar.gz">x</a>
            <a href="Freemium_legi_global_20261108-140000.tar.gz">x</a>
            <a href="LEGI_20261110-213159.tar.gz">x</a> <a href="LEGI_20261108-210452.tar.gz">x</a>
            <a href="DILA_LEGI_Presentation_20170824.pdf">x</a>"#;
        let listing = parse_listing(page).unwrap();
        assert_eq!(listing.stock.stamp, "20261108-140000");
        let stamps: Vec<_> = listing.daily.iter().map(|a| a.stamp.as_str()).collect();
        assert_eq!(stamps, ["20261108-210452", "20261110-213159"]);
    }
}
