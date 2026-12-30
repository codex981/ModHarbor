[CmdletBinding()]
param([switch]$Publish)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $repo = 'codex981/ModHarbor'
    [xml]$project = Get-Content -LiteralPath 'src/ModHarbor.csproj' -Raw
    $tag = 'v' + $project.Project.PropertyGroup.Version
    if ($tag -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+$') { throw 'Expected a stable three-part version' }
    $notes = "release/$tag.md"
    if (-not (Test-Path -LiteralPath $notes)) {throw "Missing $notes"}
    dotnet run --project tests
    if ($LASTEXITCODE) { throw 'Tests failed' }
    dotnet publish src/ModHarbor.csproj -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -o out
    if ($LASTEXITCODE) { throw 'Build failed' }
    $asset = 'out/ModHarbor.exe'
    Get-FileHash -LiteralPath $asset -Algorithm SHA256
    if ($Publish) {
        $dirty = git status --porcelain
        if ($LASTEXITCODE -or $dirty) { throw 'Commit pending changes before publishing' }
        $head = git rev-parse HEAD
        if ($LASTEXITCODE) { throw 'Cannot read HEAD' }
        $remote = gh api "repos/$repo/commits/main" --jq .sha
        if ($LASTEXITCODE -or $remote -ne $head) { throw 'Push HEAD to main before publishing' }
        $visibility = gh repo view $repo --json visibility --jq .visibility
        if ($LASTEXITCODE -or $visibility -ne 'PRIVATE') { throw 'Expected a private repository' }
        gh release create $tag $asset --repo $repo --target $head --title "ModHarbor $tag" --notes-file $notes
        if ($LASTEXITCODE) { throw 'Release creation failed' }
    }
}
finally { Pop-Location }
