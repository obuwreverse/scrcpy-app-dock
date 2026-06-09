# Build helper APK using Android SDK tools (no Gradle / IDE needed)
param(
    [string]$SdkRoot = "$env:LOCALAPPDATA\Android\Sdk",
    [string]$BuildToolsVersion = "35.0.0",
    [string]$PlatformVersion = "35"
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$buildTools = "$SdkRoot\build-tools\$BuildToolsVersion"
$platform  = "$SdkRoot\platforms\android-$PlatformVersion"
$androidJar = "$platform\android.jar"

if (-not (Test-Path $androidJar)) {
    Write-Error "android.jar not found at $androidJar. Run: sdkmanager `"platforms;android-$PlatformVersion`""
    exit 1
}

$outDir = "build"
Remove-Item -Recurse -Force $outDir -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $outDir, "$outDir\classes" | Out-Null

# 1. Compile Java
Write-Host "[1/5] javac..." -ForegroundColor Cyan
$javaSrc = Get-ChildItem -Recurse src\main\java\*.java
& javac `
    -source 1.8 -target 1.8 `
    -bootclasspath $androidJar `
    -d "$outDir\classes" `
    $javaSrc.FullName

if ($LASTEXITCODE -ne 0) { throw "javac failed" }

# 2. Convert to dex
Write-Host "[2/5] d8..." -ForegroundColor Cyan
& "$buildTools\d8.bat" `
    --lib $androidJar `
    --output $outDir `
    "$outDir\classes\com\scrcpyappdock\bridge\BridgeProvider.class"

if ($LASTEXITCODE -ne 0) { throw "d8 failed" }

# 3. Package APK with aapt (v1)
Write-Host "[3/5] aapt package..." -ForegroundColor Cyan
$manifest = Resolve-Path "src\main\AndroidManifest.xml"
& "$buildTools\aapt.exe" package `
    -f `
    -M $manifest `
    -I $androidJar `
    -F "$outDir\base.apk"

if ($LASTEXITCODE -ne 0) { throw "aapt package failed" }

# 4. Add classes.dex to APK
Write-Host "[4/5] aapt add classes.dex..." -ForegroundColor Cyan
Push-Location $outDir
& "$buildTools\aapt.exe" add base.apk classes.dex
Pop-Location
if ($LASTEXITCODE -ne 0) { throw "aapt add failed" }

# 5. Align & sign
Write-Host "[5/5] align + sign..." -ForegroundColor Cyan
& "$buildTools\zipalign.exe" -f 4 "$outDir\base.apk" "$outDir\aligned.apk"

$keystore = "$outDir\debug.keystore"
if (-not (Test-Path $keystore)) {
    # keytool has encoding issues in pwsh — delegate to cmd.exe
    $keytoolCmd = "keytool -genkey -v -keystore $keystore -alias debug -keyalg RSA -keysize 2048 -validity 365 -storepass android -keypass android -dname `"CN=scrcpy, OU=dev, O=scrcpy, L=SF, S=CA, C=US`" -noprompt"
    cmd /c "$keytoolCmd 2>&1" | Out-Null
    # keytool may exit non-zero due to stderr warnings; just check the file exists
    if (-not (Test-Path $keystore)) {
        Write-Error "Failed to generate debug keystore"
        exit 1
    }
}

& "$buildTools\apksigner.bat" sign `
    --ks $keystore `
    --ks-pass pass:android `
    --ks-key-alias debug `
    --key-pass pass:android `
    --out helper.apk `
    "$outDir\aligned.apk"

Write-Host "`nDone: helper.apk ($((Get-Item helper.apk).Length) bytes)" -ForegroundColor Green
Write-Host "Install: adb install helper.apk" -ForegroundColor Yellow
