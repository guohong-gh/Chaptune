param(
    [datetime]$Since = (Get-Date).AddMinutes(-15),
    [datetime]$Until = [datetime]::MaxValue,
    [string[]]$ExcludePaths = @(),
    [string]$LogPath = (Join-Path $env:APPDATA "com.chaptune.app\logs\chaptune.log"),
    [string]$WebViewData = (Join-Path $env:LOCALAPPDATA "com.chaptune.app\EBWebView"),
    [string]$OutPath = (Join-Path $env:TEMP "chaptune-no-media-scan.json")
)

$ErrorActionPreference = "Stop"

# `.ts` 不是媒体扩展名候选：B 站只下发 mp4/m4s/m4a，而 `.ts` 在本机
# 同时是 TypeScript 源文件后缀，纳入白名单会把源码扫描成“落盘媒体”。
$mediaExtensions = @(
    ".mp4", ".m4a", ".aac", ".mp3", ".webm", ".m4s",
    ".flv", ".mkv", ".mov", ".wav", ".ogg", ".opus"
)

$roots = @(
    $env:TEMP,
    (Join-Path $env:APPDATA "com.chaptune.app"),
    (Join-Path $env:LOCALAPPDATA "com.chaptune.app")
) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }

$excluded = @(
    $ExcludePaths |
        Where-Object { $_ } |
        ForEach-Object { [System.IO.Path]::GetFullPath($_) }
)

$mediaFiles = @(
    foreach ($root in $roots) {
        Get-ChildItem -LiteralPath $root -Recurse -File -Force -ErrorAction SilentlyContinue |
            Where-Object {
                $file = $_
                $file.LastWriteTime -ge $Since -and
                $file.LastWriteTime -le $Until -and
                $mediaExtensions -contains $file.Extension.ToLowerInvariant() -and
                -not ($excluded | Where-Object {
                    $file.FullName.StartsWith($_, [System.StringComparison]::OrdinalIgnoreCase)
                })
            } |
            Select-Object FullName, Length, LastWriteTime
    }
)

$cacheDirs = @(
    "Default\Cache",
    "Default\Code Cache",
    "Default\GPUCache",
    "Default\Media Cache"
) | ForEach-Object { Join-Path $WebViewData $_ }

$existingCacheDirs = @($cacheDirs | Where-Object { Test-Path -LiteralPath $_ })

$secretPatterns = @(
    "SESSDATA",
    "bili_jct",
    "Authorization:",
    "deadline=",
    "upsig=",
    "w_rid=",
    "token=",
    'https://[^\s"]*\?[^\s"]*(?:deadline|upsig|w_rid|token)='
)

$secretHits = @()
if (Test-Path -LiteralPath $LogPath) {
    $content = Get-Content -LiteralPath $LogPath -Raw
    foreach ($pattern in $secretPatterns) {
        if ($content -match $pattern) {
            $secretHits += $pattern
        }
    }
}

$result = [ordered]@{
    since = $Since.ToString("o")
    until = if ($Until -eq [datetime]::MaxValue) { $null } else { $Until.ToString("o") }
    excludedPaths = @($excluded)
    mediaFiles = @($mediaFiles)
    cacheDirs = @($cacheDirs)
    existingCacheDirs = @($existingCacheDirs)
    secretPatterns = @($secretHits)
    logPath = $LogPath
    ok = (@($mediaFiles).Count -eq 0 -and @($existingCacheDirs).Count -eq 0 -and @($secretHits).Count -eq 0)
}

$json = $result | ConvertTo-Json -Depth 5
Set-Content -LiteralPath $OutPath -Value $json -Encoding UTF8
$json

if (-not $result.ok) {
    exit 1
}
