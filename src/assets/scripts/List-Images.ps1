$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$p = $env:WINDOUZE_IMAGE_PATH
ConvertTo-Json -Compress -InputObject @(
    Get-WindowsImage -ImagePath $p | % { Get-WindowsImage -ImagePath $p -Index $_.ImageIndex } |
    select ImageIndex, ImageName, ImageDescription, @{n = 'Architecture'; e = { [string]$_.Architecture } }, Version)
