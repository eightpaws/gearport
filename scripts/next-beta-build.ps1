param([string]$Version)
# Print the next beta build number for $Version: max N across v<Version>-beta.N
# tags on origin/local plus one. Fetches tags first so a build made elsewhere
# is never reused.
$ErrorActionPreference = "Stop"
git fetch --tags origin *> $null
$max = 0
foreach ($t in (git tag --list "v$Version-beta.*")) {
    if ($t -match "-beta\.(\d+)$") {
        $n = [int]$Matches[1]
        if ($n -gt $max) { $max = $n }
    }
}
Write-Output ($max + 1)
