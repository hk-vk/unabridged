$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System.Runtime.InteropServices;
public static class Keys { [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, System.UIntPtr e); }
'@
New-Item -ItemType Directory -Force smoke | Out-Null
function Shot($name) {
  $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
  $bmp.Save("smoke\$name.png"); $g.Dispose(); $bmp.Dispose()
  "screenshot $name"
}
python -c "import wave; w=wave.open(r'C:\silence.wav','wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000); w.writeframes(bytes(8000*2*600)); w.close()"
$env:BETTER_AUDIBLE_TOUR = '1'
$env:BETTER_AUDIBLE_TOUR_AUDIO = 'C:\silence.wav'
$env:BETTER_AUDIBLE_TOUR_COVER = "$PWD\assets\covers\fog-line.jpg"
$env:BETTER_AUDIBLE_TOUR_HOLD = '45'
$p = Start-Process C:\t\debug\better-audible.exe -PassThru -RedirectStandardOutput smoke\stdout.txt -RedirectStandardError smoke\stderr.txt
function Wait-For($line, $seconds) {
  for ($i = 0; $i -lt $seconds; $i++) {
    if ($p.HasExited) { "app exited with code $($p.ExitCode)"; return $false }
    if ((Get-Content smoke\stdout.txt -Raw -ErrorAction SilentlyContinue) -match [regex]::Escape($line)) { return $true }
    Start-Sleep 1
  }
  "timed out waiting for $line"; return $false
}
Start-Sleep 20; Shot '1-launch'
if (Wait-For 'TOUR started' 420) {
  Start-Sleep 6; Shot '2-playing'
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File smtc.ps1 *>&1 | Tee-Object smoke\media-session.txt
  [Keys]::keybd_event(0xAF, 0, 0, [UIntPtr]::Zero); [Keys]::keybd_event(0xAF, 0, 2, [UIntPtr]::Zero)
  Start-Sleep 1.5; Shot '3-media-flyout'
  Start-Sleep 12; Shot '4-later'
  Wait-For 'TOUR mini-player' 90 | Out-Null; Shot '5-mini-player'
  Wait-For 'TOUR done' 60 | Out-Null; Shot '6-paused'
}
"--- stdout"; Get-Content smoke\stdout.txt
"--- stderr (last 60)"; Get-Content smoke\stderr.txt -Tail 60
if (!$p.HasExited) { Stop-Process $p -Force; "app still running at the end: OK" } else { "app exit code: $($p.ExitCode)" }
