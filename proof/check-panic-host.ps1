param([string]$hostExe,[string]$results,[string]$commands)
  $fullLog = Join-Path $results 'generated-unwind-full-host.log'
  Invoke-ProofCommand 'generated unwind full host' $hostExe @('--full') $fullLog
  foreach ($marker in @(
    'AC2 raw declarations passed',
    'AC4 managed wrappers passed',
    'AC5 managed Result and nil service passed',
    'AC6 callback containment and Drop passed',
    'AC8 Wire ownership and record keys passed',
    'AC9 same-bits Wire values passed')) {
    if (-not (Select-String -LiteralPath $fullLog -SimpleMatch $marker -Quiet)) { throw "Generated unwind full host did not report $marker" }
  }
  $fullAllocatorLine = Select-String -LiteralPath $fullLog -Pattern '^ALLOC counts allocs=([0-9]+) deallocs=([0-9]+)$' | Select-Object -Last 1
  if ($null -eq $fullAllocatorLine) { throw 'Generated unwind full host did not report allocator counts' }
  $fullAllocatorMatch = [regex]::Match($fullAllocatorLine.Line,'^ALLOC counts allocs=([0-9]+) deallocs=([0-9]+)$')
  if (-not $fullAllocatorMatch.Success -or [int64]$fullAllocatorMatch.Groups[1].Value -le 0 -or [int64]$fullAllocatorMatch.Groups[1].Value -ne [int64]$fullAllocatorMatch.Groups[2].Value) { throw 'Generated unwind full-host allocator counts are not positive and balanced' }

  $successLog = Join-Path $results 'panic-boundary-positive.log'
  Invoke-ProofCommand 'generated panic-boundary positive host' $hostExe @('--panic-boundary') $successLog
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS generated panic boundary cases=7 raw_controls=5 protocol_controls=6 finally=true payload_drop=true' -Quiet)) { throw 'Generated panic-boundary host did not report all positive assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS generated panic arity zero=2 pair=2 five=2 ordered=true single_call=true unchanged_result=true' -Quiet)) { throw 'Generated panic-boundary host did not report zero and multiple-input assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS generated unit panic boundary normal=2 panic=2 raw_controls=3 protocol_controls=6 ordered=true single_call=true guard_cleanup=true payload_drop=true' -Quiet)) { throw 'Generated unit panic-boundary host did not report all procedure assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS generated u32 panic boundary values=0,2147483647,2147483648,4294967295 mixed_order=true raw_sentinel=true single_call=true payload_drop=true' -Quiet)) { throw 'Generated u32 panic-boundary host did not report all unsigned assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS generated scalar panic boundary values=13 mixed_order=true raw_sentinels=13 single_call=true guard_cleanup=true payload_cleanup=true recovery=true' -Quiet)) { throw 'Generated scalar panic-boundary host did not report all scalar assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS panic boundary samebits=5 pod_records=7 tags=4 calls=38 raw_sentinels=17 panic_once=true guard_cleanup=true payload_cleanup=true' -Quiet)) { throw 'Generated same-bits/POD panic-boundary host did not report all assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS panic boundary borrowed=6 managed=5 callbacks=5 fnptr=1 calls=39 raw_sentinels=11 payloads=23 cleanup=true recovery=true' -Quiet)) { throw 'Generated borrowed/managed panic-boundary host did not report all assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS panic boundary Wire nested=true vec_map=true option=true samebits=true record_key=true malformed=true calls=19 raw_sentinels=6 panic=12 cleanup=true' -Quiet)) { throw 'Generated Wire panic-boundary host did not report all assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS panic boundary setup cleanup two_strings=true second_conversion=true first_rust_alloc=1 first_rust_free=1 body_calls=0 delphi_temp_cleanup=true' -Quiet)) { throw 'Generated panic-boundary two-String setup cleanup host did not report all assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS native service callback_ctor normal=true callback_primary=true owner_drop_once=true secondary_drop_panic=true method_poison=true reentrant_close=true deferred_destroy=true allocation_failure=true no_leak=true' -Quiet)) { throw 'Generated native service callback-constructor host did not report all assertions' }
  if (-not (Select-String -LiteralPath $successLog -SimpleMatch 'PASS native pointer services unique_zst=2 distinct=2 shared_arc_zst=2 distinct=2 reentrant=true null=true drops_exact=true ordinary_pointer=true' -Quiet)) { throw 'Generated native pointer service host did not report all assertions' }
  $allocatorLine = Select-String -LiteralPath $successLog -Pattern '^ALLOC panic-boundary counts allocs=([0-9]+) deallocs=([0-9]+)$' | Select-Object -Last 1
  if ($null -eq $allocatorLine) { throw 'Generated panic-boundary host did not report allocator counts' }
  $allocatorMatch = [regex]::Match($allocatorLine.Line,'^ALLOC panic-boundary counts allocs=([0-9]+) deallocs=([0-9]+)$')
  if (-not $allocatorMatch.Success -or [int64]$allocatorMatch.Groups[1].Value -le 0 -or [int64]$allocatorMatch.Groups[1].Value -ne [int64]$allocatorMatch.Groups[2].Value) { throw 'Generated panic-boundary allocator counts are not positive and balanced' }
  $serviceLog = Join-Path $results 'service-disposal-positive.log'
  Invoke-ProofCommand 'generated service disposal positive host' $hostExe @('--service-disposal') $serviceLog
  if (-not (Select-String -LiteralPath $serviceLog -SimpleMatch 'PASS service disposal normal=true constructor_panic_cleanup=true mutation_poison=true poisoned_disposal=true destructor_panic_consumes=true stale_rejected=true fresh_recovery=true finally=true' -Quiet)) { throw 'Generated service-disposal host did not report all positive assertions' }
  $serviceAllocatorLine = Select-String -LiteralPath $serviceLog -Pattern '^ALLOC service-disposal counts allocs=([0-9]+) deallocs=([0-9]+)$' | Select-Object -Last 1
  if ($null -eq $serviceAllocatorLine) { throw 'Generated service-disposal host did not report allocator counts' }
  $serviceAllocatorMatch = [regex]::Match($serviceAllocatorLine.Line,'^ALLOC service-disposal counts allocs=([0-9]+) deallocs=([0-9]+)$')
  if (-not $serviceAllocatorMatch.Success -or [int64]$serviceAllocatorMatch.Groups[1].Value -le 0 -or [int64]$serviceAllocatorMatch.Groups[1].Value -ne [int64]$serviceAllocatorMatch.Groups[2].Value) { throw 'Generated service-disposal allocator counts are not positive and balanced' }
  $controlMessages = @{ text='panic boundary diagnostic text'; finally='panic boundary finally'; status='panic boundary diagnostic status/lengths'; payload='panic boundary Rust payload cleanup'; forwarding='panic boundary forwarded argument order'; 'unit-forwarding'='unit panic boundary forwarded argument order'; 'u32-forwarding'='u32 forwarding preserves 2147483648 as unsigned'; 'scalar-u64-forwarding'='scalar u64 forwarding preserves high-bit value' }
  foreach ($control in @('text','finally','status','payload','forwarding','unit-forwarding','u32-forwarding','scalar-u64-forwarding')) {
    $name = "generated panic-boundary control $control"
    $controlLog = Join-Path $results "panic-boundary-control-$control.log"
    Invoke-ProofCommand $name $hostExe @("--panic-boundary-control-$control") $controlLog -ExpectFailure -FailureText $controlMessages[$control]
    if (-not (Select-String -LiteralPath $commands -SimpleMatch ("EXIT {0}: 2" -f $name) -Quiet)) { throw "$name did not exit with status 2" }
  }
  $generatedServiceLog = Join-Path $results 'generated-service-lifecycle-positive.log'
  Invoke-ProofCommand 'generated service lifecycle positive host' $hostExe @('--generated-service-lifecycle') $generatedServiceLog
  if (-not (Select-String -LiteralPath $generatedServiceLog -SimpleMatch 'PASS generated service lifecycle constructor_cleanup=true busy_rejection=true normal_close_free=true local_closed_call=true method_poison=true close_panic_consumed=true destructor_exception_preserved=true fresh_recovery=true' -Quiet)) { throw 'Generated service-lifecycle host did not report all positive assertions' }
  $generatedServiceAllocatorLine = Select-String -LiteralPath $generatedServiceLog -Pattern '^ALLOC generated-service-lifecycle counts allocs=([0-9]+) deallocs=([0-9]+)$' | Select-Object -Last 1
  if ($null -eq $generatedServiceAllocatorLine) { throw 'Generated service-lifecycle host did not report allocator counts' }
  $generatedServiceAllocatorMatch = [regex]::Match($generatedServiceAllocatorLine.Line,'^ALLOC generated-service-lifecycle counts allocs=([0-9]+) deallocs=([0-9]+)$')
  if (-not $generatedServiceAllocatorMatch.Success -or [int64]$generatedServiceAllocatorMatch.Groups[1].Value -le 0 -or [int64]$generatedServiceAllocatorMatch.Groups[1].Value -ne [int64]$generatedServiceAllocatorMatch.Groups[2].Value) { throw 'Generated service-lifecycle allocator counts are not positive and balanced' }
  $lifecycleControlMessages = @{
    'token-reset'='Raw assertion failed: generated-token-reset'
    'destructor-preservation'='Raw assertion failed: destructor-exception-preservation'
  }
  foreach ($control in @('token-reset','destructor-preservation')) {
    $name = "generated service lifecycle control $control"
    $controlLog = Join-Path $results "generated-service-lifecycle-control-$control.log"
    Invoke-ProofCommand $name $hostExe @("--generated-service-lifecycle-control-$control") $controlLog -ExpectFailure -FailureText $lifecycleControlMessages[$control]
    if (-not (Select-String -LiteralPath $commands -SimpleMatch ("EXIT {0}: 2" -f $name) -Quiet)) { throw "$name did not exit with status 2" }
  }
  $serviceControlMessages = @{
    reuse='Raw assertion failed: service stale token rejection control'
    drop='Raw assertion failed: service destructor field cleanup control'
  }
  foreach ($control in @('reuse','drop')) {
    $name = "generated service-disposal control $control"
    $controlLog = Join-Path $results "service-disposal-control-$control.log"
    Invoke-ProofCommand $name $hostExe @("--service-disposal-control-$control") $controlLog -ExpectFailure -FailureText $serviceControlMessages[$control]
    if (-not (Select-String -LiteralPath $commands -SimpleMatch ("EXIT {0}: 2" -f $name) -Quiet)) { throw "$name did not exit with status 2" }
  }