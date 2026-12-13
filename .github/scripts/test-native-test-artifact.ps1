$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'native-test-artifact.ps1')

if ((Select-P4kxNativeTestArtifact success 17 skipped '') -cne '17') {
    throw 'The first successful upload must supply the archive.'
}
if ((Select-P4kxNativeTestArtifact failure 17 success 23) -cne '23') {
    throw 'Only the successful retry may supply the archive.'
}
foreach ($first in 'success', 'failure', 'cancelled', 'skipped') {
    foreach ($retry in 'success', 'failure', 'cancelled', 'skipped') {
        if ("$first/$retry" -cin 'success/skipped', 'failure/success') { continue }
        try {
            Select-P4kxNativeTestArtifact $first 17 $retry 23
        } catch {
            if ($_.Exception.Message -cne 'No unambiguous successful native test archive upload.') { throw }
            continue
        }
        throw "Accepted invalid upload outcomes $first/$retry."
    }
}
Assert-P4kxNativeTestArtifactId '9007199254740991'
foreach ($invalid in '', '9007199254740992', '10000000000000000', '0',
        '-1', '01', '17,23', '17x', "17`n", ' 17', '1.2') {
    foreach ($first in 'success', 'failure') {
        try {
            if ($first -ceq 'success') {
                Select-P4kxNativeTestArtifact success $invalid skipped ''
            } else {
                Select-P4kxNativeTestArtifact failure 17 success $invalid
            }
        } catch {
            if ($_.Exception.Message -cne 'Expected exactly one native test archive ID.') { throw }
            continue
        }
        throw "Accepted an invalid archive ID after $first."
    }
}
