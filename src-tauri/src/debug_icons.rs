use std::fs;
use std::path::Path;
use std::process::Command;

fn hidden(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        eprintln!("usage: debug-icons <adb> <aapt> <serial> <package_name>");
        return;
    }
    let adb = &args[1];
    let aapt = &args[2];
    let serial = &args[3];
    let pkg = &args[4];

    let pkg_safe = pkg.replace(|c: char| !c.is_alphanumeric() && c != '.', "_");
    let out_dir = Path::new("debug-icons-out");
    fs::create_dir_all(out_dir).ok();
    let pkg_out = out_dir.join(&pkg_safe);
    fs::create_dir_all(&pkg_out).ok();

    println!("Package: {}", pkg);

    // 1. pm path
    let pm_out = hidden(adb)
        .args(["-s", serial, "shell", "pm", "path", pkg])
        .output()
        .expect("pm path");
    let stdout = String::from_utf8_lossy(&pm_out.stdout);
    let remote = stdout
        .lines()
        .find_map(|l| l.strip_prefix("package:"))
        .map(|r| r.trim())
        .expect("no apk path");
    println!("APK: {}", remote);

    // 2. Pull
    let apk_path = out_dir.join(format!("{}.apk", pkg_safe));
    if !apk_path.exists() {
        hidden(adb)
            .args(["-s", serial, "pull", remote])
            .arg(&apk_path)
            .output()
            .expect("pull");
    }
    println!("APK cached: {}", apk_path.display());

    // 3. aapt dump badging — raw output
    let aapt_output = hidden(aapt)
        .arg("dump")
        .arg("badging")
        .arg(&apk_path)
        .output()
        .expect("aapt");
    let badging = String::from_utf8_lossy(&aapt_output.stdout);

    // Print all icon-related lines
    println!("\n--- ALL icon-related badging lines ---");
    for line in badging.lines() {
        let t = line.trim();
        if t.contains("icon")
            && (t.starts_with("application")
                || t.starts_with("uses-")
                || t.starts_with("supports-"))
        {
            println!("  {}", t);
        }
    }

    // 4. Extract ALL candidate icons from badging
    println!("\n--- Extracting ALL icon candidates from badging ---");
    let mut index = 0;
    for line in badging.lines() {
        let t = line.trim();
        let (label, path) = if t.starts_with("application:") {
            let p = t
                .split_whitespace()
                .find_map(|part| part.strip_prefix("icon='")?.strip_suffix('\''));
            ("app", p)
        } else if let Some(rest) = t.strip_prefix("application-icon-") {
            let p = rest.split_once(':').map(|(_, pp)| pp.trim_matches('\''));
            if let Some(p) = p {
                (rest, Some(p))
            } else {
                continue;
            }
        } else {
            continue;
        };
        if let Some(icon_path) = path {
            index += 1;
            let ext = if icon_path.ends_with(".png") {
                "png"
            } else if icon_path.ends_with(".webp") {
                "webp"
            } else if icon_path.ends_with(".jpg") || icon_path.ends_with(".jpeg") {
                "jpg"
            } else {
                Path::new(icon_path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("bin")
            };

            let label_part = label.split_once(':').map(|(x, _)| x).unwrap_or(label);
            let target = pkg_out.join(format!(
                "{:02}_{}.{}",
                index,
                label_part.replace(['/', '\\', ':'], "_"),
                ext
            ));
            try_extract(
                &apk_path,
                &pkg_out,
                icon_path,
                &target,
                &format!("{:02}", index),
            );
        }
    }

    // 5. ALSO try brute-force extracting non-adaptive legacy PNG icons
    //    Adaptive-icon apps only declare XML in the manifest, but often still
    //    ship legacy PNGs at mipmap-{density}/ic_launcher.png that we can use.
    println!("\n--- Brute-force legacy PNG extraction ---");
    let densities = ["xxxhdpi", "xxhdpi", "xhdpi", "hdpi", "mdpi"];
    let icon_names = ["ic_launcher", "ic_launcher_round", "icon", "logo"];
    for density in &densities {
        for name in &icon_names {
            for ext in &["png", "webp", "jpg"] {
                let candidate = format!("res/mipmap-{}/{}_v4/{}.{}", density, density, name, ext);
                // also try without _v4 suffix
                let candidate2 = format!("res/mipmap-{}/{}.{}", density, name, ext);
                // also try drawable
                let candidate3 = format!("res/drawable-{}/{}.{}", density, name, ext);

                for c in &[&candidate, &candidate2, &candidate3] {
                    let try_path = Path::new(c);
                    let try_name = try_path.file_name().unwrap_or_default().to_string_lossy();
                    let target = pkg_out.join(format!("brute_{}", try_name));
                    if !target.exists() {
                        try_extract(&apk_path, &pkg_out, c, &target, "brute");
                    }
                }
            }
        }
    }
}

fn try_extract(apk_path: &Path, pkg_out: &Path, icon_path: &str, target: &Path, label: &str) {
    if target.exists() {
        println!(
            "  [{}] {} -> {} (already extracted)",
            label,
            icon_path,
            target.file_name().unwrap().to_string_lossy()
        );
        return;
    }
    let tar = Command::new("tar.exe")
        .args(["-xf", &apk_path.to_string_lossy(), "-C"])
        .arg(&pkg_out)
        .arg(icon_path.trim_start_matches('/'))
        .output();
    match tar {
        Ok(out) if out.status.success() => {
            let extracted = pkg_out.join(icon_path.trim_start_matches('/'));
            if extracted.exists() {
                let _ = fs::rename(&extracted, target);
                let size = fs::metadata(target).map(|m| m.len()).unwrap_or(0);
                println!(
                    "  [{}] {} -> {} ({} bytes)",
                    label,
                    icon_path,
                    target.file_name().unwrap().to_string_lossy(),
                    size
                );
            } else {
                let _ = fs::remove_dir_all(&pkg_out.join("res"));
            }
        }
        _ => {} // silently skip failures during brute-force
    }
}
