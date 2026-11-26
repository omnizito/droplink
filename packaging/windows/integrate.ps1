param(
    [Parameter(Mandatory=$true)][string]$Executable,
    [switch]$Explorer,
    [switch]$PrivateFirewall
)
$ErrorActionPreference = "Stop"
$program = (Resolve-Path -LiteralPath $Executable).Path
if ($Explorer) {
    foreach ($kind in @("*","Directory")) {
        $menu = "Registry::HKEY_CURRENT_USER\Software\Classes\$kind\shell\DropLink"
        [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Software\Classes\$kind\shell\DropLink\command").Close()
        Set-Item -LiteralPath $menu -Value "Send with DropLink"
        Set-Item -LiteralPath "$menu\command" -Value ('"{0}" "%1"' -f $program)
    }
}
if ($PrivateFirewall) {
    $choice = Read-Host "Allow incoming UDP for this executable on private local subnets? Type ALLOW"
    if ($choice -ceq "ALLOW") {
        New-NetFirewallRule -DisplayName "DropLink local transfers" -Program $program -Profile Private -RemoteAddress LocalSubnet -Direction Inbound -Protocol UDP -Action Allow
    }
}
