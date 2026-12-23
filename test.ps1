$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
Add-Type -AssemblyName System.Drawing
$frame = [Drawing.Bitmap]::new(1804,1015)
$g = [Drawing.Graphics]::FromImage($frame)
$label = [Drawing.Bitmap]::FromFile("$PWD\phrase.png")
$g.Clear([Drawing.Color]::FromArgb(48,48,48))
$g.FillEllipse([Drawing.Brushes]::MediumSeaGreen,728,948,15,14)
$g.DrawImageUnscaled($label,751,949)
$g.FillRectangle([Drawing.Brushes]::White,846,951,5,10)
$frame.Save("$PWD\synthetic.png",[Drawing.Imaging.ImageFormat]::Png)
$g.Dispose()
$frame.Dispose()
$label.Dispose()
$exit = (Start-Process .\EMS-Tracker.exe -ArgumentList '--test synthetic.png' -Wait -PassThru -WindowStyle Hidden).ExitCode
if ($exit -ne 0) { Get-Content error.log; throw "Test failed ($exit)" }
Write-Output 'Offline tests passed'

