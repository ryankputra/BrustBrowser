#[allow(dead_code)]
pub fn cmp_ver(a: &str, b: &str) -> i32 {
    fn parts(v: &str) -> Vec<i32> {
        v.trim()
            .trim_start_matches('v')
            .trim_start_matches('V')
            .split('.')
            .map(|x| {
                x.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<i32>()
                    .unwrap_or(0)
            })
            .collect()
    }
    let pa = parts(a);
    let pb = parts(b);
    let n = pa.len().max(pb.len());
    for i in 0..n {
        let da = *pa.get(i).unwrap_or(&0);
        let db = *pb.get(i).unwrap_or(&0);
        if da > db {
            return 1;
        }
        if da < db {
            return -1;
        }
    }
    0
}

pub fn pick_json_string(json: &str, key: &str) -> String {
    let needle = format!("\"{}\"", key);
    let Some(mut idx) = json.find(&needle) else {
        return String::new();
    };
    idx += needle.len();
    let bytes = json.as_bytes();
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    if idx >= bytes.len() || bytes[idx] != b':' {
        return String::new();
    }
    idx += 1;
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    if idx >= bytes.len() || bytes[idx] != b'"' {
        return String::new();
    }
    let rest = &json[idx + 1..];
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('n') => out.push(' '),
                Some('r') => {}
                Some('t') => out.push(' '),
                Some(other) => out.push(other),
                None => break,
            },
            other => out.push(other),
        }
    }
    out
}

pub fn fetch_update_manifest(url: &str) -> Result<(String, String, String), String> {
    let u = url.trim();
    if u.is_empty() {
        return Err("URL pembaruan belum diatur".into());
    }
    if !(u.starts_with("https://") || u.starts_with("http://")) {
        return Err("URL pembaruan harus diawali http:// atau https://".into());
    }
    let script = format!(
        "$ErrorActionPreference='Stop'; $u='{}'; $r=Invoke-RestMethod -Uri $u -UseBasicParsing; $v=@($r.version,$r.latest | Where-Object {{ $_ }}) | Select-Object -First 1; $d=@($r.url,$r.download,$r.download_url | Where-Object {{ $_ }}) | Select-Object -First 1; $n=$r.notes; [pscustomobject]@{{version=[string]$v;url=[string]$d;notes=[string]$n}} | ConvertTo-Json -Compress",
        u.replace("'", "''")
    );
    let mut cmd = std::process::Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if e.is_empty() {
            "gagal cek pembaruan".into()
        } else {
            e.chars().take(180).collect()
        });
    }
    let body = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let v = pick_json_string(&body, "version");
    let d = pick_json_string(&body, "url");
    let n = pick_json_string(&body, "notes");
    if v.is_empty() {
        return Err("manifest pembaruan tidak valid".into());
    }
    Ok((v, d, n))
}


/// Unduh paket zip rilis, ekstrak dengan aman, buat script pengganti, lalu jalankan terpisah.
/// Pemanggil harus keluar dari aplikasi setelah fungsi ini mengembalikan Ok(()).
pub fn install_update_from_url(url: &str) -> Result<(), String> {
    let u = url.trim();
    if !(u.starts_with("https://") || u.starts_with("http://")) {
        return Err("URL pembaruan tidak valid".into());
    }
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_dir = current_exe
        .parent()
        .ok_or_else(|| "Folder aplikasi tidak ditemukan".to_string())?;
    let exe_name = current_exe
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("brust-browser.exe");

    let script = format!(
        r#"$ErrorActionPreference='Stop';
$zip=Join-Path $env:TEMP 'brust-update.zip';
$stage=Join-Path $env:TEMP 'brust-update-stage';
if(Test-Path $zip){{Remove-Item $zip -Force}};
if(Test-Path $stage){{Remove-Item $stage -Recurse -Force}};
Invoke-WebRequest -Uri '{}' -OutFile $zip -UseBasicParsing;
Add-Type -AssemblyName System.IO.Compression.FileSystem;
[System.IO.Compression.ZipFile]::ExtractToDirectory($zip, $stage);
$newExe=Get-ChildItem -Path $stage -Filter 'brust-browser.exe' -Recurse | Select-Object -First 1;
if(-not $newExe){{throw 'brust-browser.exe tidak ditemukan di dalam zip'}};
$srcDir=$newExe.DirectoryName;
$dest='{}';
$cmdPath=Join-Path $env:TEMP 'brust-apply-update.cmd';
$lines=@(
  '@echo off',
  'timeout /t 2 /nobreak >nul',
  ('copy /y "' + (Join-Path $srcDir 'brust-browser.exe') + '" "' + (Join-Path $dest '{}') + '" >nul'),
  ('if exist "' + (Join-Path $srcDir 'WebView2Loader.dll') + '" copy /y "' + (Join-Path $srcDir 'WebView2Loader.dll') + '" "' + (Join-Path $dest 'WebView2Loader.dll') + '" >nul'),
  ('if exist "' + (Join-Path $srcDir 'brust.ico') + '" copy /y "' + (Join-Path $srcDir 'brust.ico') + '" "' + (Join-Path $dest 'brust.ico') + '" >nul'),
  ('start "" "' + (Join-Path $dest '{}') + '"'),
  ('rmdir /s /q "' + $stage + '" >nul 2>&1'),
  ('del /f /q "' + $zip + '" >nul 2>&1'),
  '(goto) 2>nul & del "%~f0"'
);
[System.IO.File]::WriteAllLines($cmdPath, $lines);
Start-Process -FilePath 'cmd.exe' -ArgumentList @('/c', ('"' + $cmdPath + '"')) -WindowStyle Hidden"#,
        u.replace("'", "''"),
        exe_dir.to_string_lossy().replace("'", "''"),
        exe_name,
        exe_name
    );
    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if e.is_empty() {
            "gagal mengunduh atau mengekstrak pembaruan".into()
        } else {
            e.chars().take(180).collect()
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::cmp_ver;

    #[test]
    fn cmp_ver_orders() {
        assert_eq!(cmp_ver("0.1.0", "0.2.0"), -1);
        assert_eq!(cmp_ver("1.0.0", "1.0.0"), 0);
        assert_eq!(cmp_ver("v2.0.0", "1.9.9"), 1);
    }
}
