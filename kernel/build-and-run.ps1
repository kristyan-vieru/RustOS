param(
    [string]$Display = "default",
    [string]$Serial = "file:build/serial.log",
    [int]$TimeoutSeconds = 0
)

$ErrorActionPreference = "Stop"
$scriptRoot = Split-Path -Parent $MyInvocation.MyCommand.Definition
Set-Location $scriptRoot

$qemu = "C:\Program Files\qemu\qemu-system-x86_64.exe"
if (-not (Test-Path -LiteralPath $qemu)) {
    $qemu = "qemu-system-x86_64"
}

Write-Host "[build-and-run] building kernel (x86_64-unknown-none) ..."
cargo build --release -p kernel --target x86_64-unknown-none | Out-Null

Write-Host "[build-and-run] building bootloader (x86_64-unknown-uefi) ..."
cargo build --release -p bootloader --target x86_64-unknown-uefi | Out-Null

$esp = "$scriptRoot\build\esp"
Remove-Item -Recurse -Force $esp -ErrorAction SilentlyContinue | Out-Null
New-Item -ItemType Directory -Force -Path "$esp\EFI\BOOT" | Out-Null
New-Item -ItemType Directory -Force -Path "$esp\EFI\RUSTOS" | Out-Null

$bootLoaderSrc = Get-ChildItem -Path "target/x86_64-unknown-uefi/release/" | Where-Object Name -in @("bootloader.efi", "bootloader") | Select-Object -First 1
if (-not $bootLoaderSrc) {
    Write-Error "[build-and-run] bootloader binary not found"
}
Copy-Item -Path $bootLoaderSrc.FullName -Destination "$esp\EFI\BOOT\BOOTX64.EFI" -Force

$kernelSrc = "target/x86_64-unknown-none/release/kernel"
if (-not (Test-Path -LiteralPath $kernelSrc)) {
    Write-Error "[build-and-run] kernel binary not found"
}
Copy-Item -Path $kernelSrc -Destination "$esp\EFI\RUSTOS\kernel.elf" -Force

Write-Host "[build-and-run] ESP layout:"
Get-ChildItem -Recurse -Path $esp | Select-Object FullName

$qemuArgs = @(
    "-machine", "q35",
    "-m", "512M",
    "-drive", "if=pflash,format=raw,readonly=on,file=""C:\Program Files\qemu\share\edk2-x86_64-code.fd""",
    "-drive", "format=raw,file=fat:rw:build/esp",
    "-serial", $Serial,
    "-display", $Display,
    "-net", "none"
)

Write-Host "[build-and-run] starting QEMU ..."

if ($TimeoutSeconds -gt 0) {
    $process = Start-Process -FilePath $qemu -ArgumentList $qemuArgs -PassThru -WindowStyle Hidden
    $waitMs = $TimeoutSeconds * 1000
    if (-not $process.WaitForExit($waitMs)) {
        Write-Host "[build-and-run] timeout of ${TimeoutSeconds}s reached, stopping QEMU"
        Stop-Process -Id $process.Id -Force
        $process.WaitForExit()
    }
    $exitCode = $process.ExitCode
} else {
    & $qemu @qemuArgs
    $exitCode = $LASTEXITCODE
}

$logPath = "$scriptRoot\build\serial.log"
if (Test-Path -LiteralPath $logPath) {
    Write-Host "`n--- build/serial.log ---"
    Get-Content -LiteralPath $logPath
    Write-Host "--- end ---"
    if (Select-String -Pattern "\[KERNEL\] RustOS x64 kernel entry reached!" -Path $logPath -Quiet) {
        Write-Host "`n[build-and-run] VERIFIED: kernel entry confirmation found in serial log"
        exit 0
    }
    Write-Host "`n[build-and-run] FAILED: kernel entry confirmation NOT found in serial log"
    exit 1
}

Write-Host "[build-and-run] QEMU exit code: $exitCode"
exit $exitCode
