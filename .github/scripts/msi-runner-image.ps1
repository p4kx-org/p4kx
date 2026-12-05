function Get-P4kxMsiRunnerImage {
    $runner = @{}
    $runnerVariables = @{image_os = 'ImageOS'; image_version = 'ImageVersion'; runner_version = 'RUNNER_VERSION'}
    foreach ($key in $runnerVariables.Keys) {
        $value = [Environment]::GetEnvironmentVariable($runnerVariables[$key])
        if ($value -cmatch '\A[A-Za-z0-9._-]{1,80}\z') { $runner[$key] = $value }
    }
    return $runner
}
