program NativeOwnerReentryProbe;

{$APPTYPE CONSOLE}
{$H+}

uses
  System.SysUtils;

type
  TProbeCallback = reference to procedure;
  EDelphiRustService = class(Exception);
  ECallbackProbe = class(Exception);
  EDisposeProbe = class(Exception);

var
  NewInstanceCount: Integer;
  FreeInstanceCount: Integer;
  DeferredFreeInstanceCount: Integer;
  DestroyCount: Integer;
  DeferredDestroyCount: Integer;
  HandleDisposeCount: Integer;
  DisposeErrorContainedCount: Integer;
  MethodEntryCount: Integer;
  MethodExitCount: Integer;
  BusyCallCount: Integer;
  BusyCloseCount: Integer;

type
  TReentryOwner = class
  private
    FCallDepth: Integer;
    FDestroyPending: Boolean;
    FHandleLive: Boolean;
    FThrowOnDispose: Boolean;
  protected
    procedure FreeInstance; override;
  public
    class function NewInstance: TObject; override;
    constructor Create(ThrowOnDispose: Boolean);
    destructor Destroy; override;
    procedure Invoke(const Callback: TProbeCallback);
    procedure ReenterAndRequestFree(AlsoRaise: Boolean);
    procedure Call;
    procedure Close;
    function HandleLive: Boolean;
  end;

class function TReentryOwner.NewInstance: TObject;
begin
  Result := inherited NewInstance;
  Inc(NewInstanceCount);
end;

procedure TReentryOwner.FreeInstance;
begin
  if FCallDepth > 0 then
  begin
    FDestroyPending := True;
    Inc(DeferredFreeInstanceCount);
    Exit;
  end;
  Inc(FreeInstanceCount);
  inherited FreeInstance;
end;

constructor TReentryOwner.Create(ThrowOnDispose: Boolean);
begin
  inherited Create;
  FCallDepth := 0;
  FDestroyPending := False;
  FHandleLive := True;
  FThrowOnDispose := ThrowOnDispose;
end;

destructor TReentryOwner.Destroy;
begin
  Inc(DestroyCount);
  if FCallDepth > 0 then
  begin
    FDestroyPending := True;
    Inc(DeferredDestroyCount);
    Exit;
  end;
  try
    if FHandleLive then
    begin
      FHandleLive := False;
      Inc(HandleDisposeCount);
      if FThrowOnDispose then
      begin
        try
          raise EDisposeProbe.Create('simulated Rust disposal failure');
        except
          on E: EDisposeProbe do
            Inc(DisposeErrorContainedCount);
        end;
      end;
    end;
  finally
    inherited Destroy;
  end;
end;

procedure TReentryOwner.Invoke(const Callback: TProbeCallback);
var
  PrimaryException: TObject;
begin
  if not FHandleLive then
    raise EDelphiRustService.Create('owner is closed');
  if FCallDepth <> 0 then
    raise EDelphiRustService.Create('owner is busy');

  Inc(FCallDepth);
  Inc(MethodEntryCount);
  PrimaryException := nil;
  try
    try
      Callback();
      if not FHandleLive then
        raise Exception.Create('owner became inactive during its method');
    except
      on E: Exception do
        PrimaryException := AcquireExceptionObject;
    end;
  finally
    Dec(FCallDepth);
  end;

  if (FCallDepth = 0) and FDestroyPending then
  begin
    FDestroyPending := False;
    try
      Free;
    except
      on E: Exception do
      begin
        if PrimaryException = nil then
          PrimaryException := AcquireExceptionObject
        else
          AcquireExceptionObject.Free;
      end;
    end;
  end;

  Inc(MethodExitCount);
  if PrimaryException <> nil then
    raise Exception(PrimaryException);
end;

procedure TReentryOwner.ReenterAndRequestFree(AlsoRaise: Boolean);
var
  Rejected: Boolean;
begin
  Rejected := False;
  try
    Call;
  except
    on E: EDelphiRustService do
    begin
      Rejected := E.Message = 'owner is busy';
      Inc(BusyCallCount);
    end;
  end;
  if not Rejected then
    raise Exception.Create('reentrant method was not rejected');

  Rejected := False;
  try
    Close;
  except
    on E: EDelphiRustService do
    begin
      Rejected := E.Message = 'owner is busy';
      Inc(BusyCloseCount);
    end;
  end;
  if not Rejected then
    raise Exception.Create('busy Close was not rejected');
  if not FHandleLive then
    raise Exception.Create('busy calls lost the live handle');

  Free;
  if (FCallDepth = 0) or not FHandleLive or not FDestroyPending or
     (HandleDisposeCount <> 0) or (FreeInstanceCount <> 0) then
    raise Exception.Create('reentrant Free was not deferred while busy');

  if AlsoRaise then
    raise ECallbackProbe.Create('primary callback failure');
end;

procedure TReentryOwner.Call;
begin
  if FCallDepth <> 0 then
    raise EDelphiRustService.Create('owner is busy');
  if not FHandleLive then
    raise EDelphiRustService.Create('owner is closed');
end;

procedure TReentryOwner.Close;
begin
  if FCallDepth <> 0 then
    raise EDelphiRustService.Create('owner is busy');
  if FHandleLive then
  begin
    FHandleLive := False;
    Inc(HandleDisposeCount);
    if FThrowOnDispose then
      raise EDisposeProbe.Create('simulated Rust disposal failure');
  end;
end;

function TReentryOwner.HandleLive: Boolean;
begin
  Result := FHandleLive;
end;

procedure Require(Condition: Boolean; const MessageText: string);
begin
  if not Condition then
    raise Exception.Create(MessageText);
end;

procedure ResetCounters;
begin
  NewInstanceCount := 0;
  FreeInstanceCount := 0;
  DeferredFreeInstanceCount := 0;
  DestroyCount := 0;
  DeferredDestroyCount := 0;
  HandleDisposeCount := 0;
  DisposeErrorContainedCount := 0;
  MethodEntryCount := 0;
  MethodExitCount := 0;
  BusyCallCount := 0;
  BusyCloseCount := 0;
end;

procedure RunNormalReentry;
var
  Owner: TReentryOwner;
begin
  ResetCounters;
  Owner := TReentryOwner.Create(False);
  try
    Owner.Invoke(
      procedure
      begin
        Owner.ReenterAndRequestFree(False);
      end);
    Owner := nil;
    Require((NewInstanceCount = 1) and (FreeInstanceCount = 1),
      'normal owner allocation and FreeInstance balance');
    Require((DestroyCount = 2) and (DeferredDestroyCount = 1),
      'normal deferred Destroy runs once while busy and once at finalization');
    Require((HandleDisposeCount = 1) and (DeferredFreeInstanceCount <= 1),
      'normal deferred handle disposal and FreeInstance');
    Require((MethodEntryCount = 1) and (MethodExitCount = 1),
      'normal active method exits once');
    Require((BusyCallCount = 1) and (BusyCloseCount = 1),
      'normal reentrant method and Close are rejected');
    Writeln('OBS normal deferred_freeinstance_attempts=', DeferredFreeInstanceCount);
  except
    if Owner <> nil then
      Owner.Free;
    raise;
  end;
end;

procedure RunPrimaryExceptionReentry;
var
  Owner: TReentryOwner;
  CallbackCaught: Boolean;
begin
  ResetCounters;
  Owner := TReentryOwner.Create(True);
  CallbackCaught := False;
  try
    try
      Owner.Invoke(
        procedure
        begin
          Owner.ReenterAndRequestFree(True);
        end);
    except
      on E: ECallbackProbe do
        CallbackCaught := E.Message = 'primary callback failure';
    end;
    Owner := nil;
    Writeln('OBS exceptional callback_caught=', Ord(CallbackCaught),
      ' newinstance=', NewInstanceCount, ' freeinstance=', FreeInstanceCount,
      ' deferred_freeinstance=', DeferredFreeInstanceCount,
      ' destroy=', DestroyCount, ' deferred_destroy=', DeferredDestroyCount,
      ' dispose=', HandleDisposeCount, ' method_entry=', MethodEntryCount,
      ' method_exit=', MethodExitCount, ' busy_call=', BusyCallCount,
      ' busy_close=', BusyCloseCount);
    Require(CallbackCaught,
      'primary callback exception survives deferred disposal failure');
    Require((NewInstanceCount = 1) and (FreeInstanceCount = 1),
      'exceptional owner allocation and FreeInstance balance');
    Require((DestroyCount = 2) and (DeferredDestroyCount = 1),
      'exceptional deferred Destroy counts');
    Require((HandleDisposeCount = 1) and (DeferredFreeInstanceCount <= 1),
      'exceptional deferred disposal consumes one handle');
    Require(DisposeErrorContainedCount = 1,
      'Destroy contains its simulated disposal diagnostic');
    Require((MethodEntryCount = 1) and (MethodExitCount = 1),
      'exceptional active method exits once');
    Require((BusyCallCount = 1) and (BusyCloseCount = 1),
      'exceptional reentrant method and Close are rejected');
    Writeln('OBS exceptional deferred_freeinstance_attempts=', DeferredFreeInstanceCount);
  except
    if Owner <> nil then
      Owner.Free;
    raise;
  end;
end;

procedure RunExplicitCloseFailure;
var
  Owner: TReentryOwner;
  CloseCaught: Boolean;
begin
  ResetCounters;
  Owner := TReentryOwner.Create(True);
  CloseCaught := False;
  try
    try
      Owner.Close;
    except
      on E: EDisposeProbe do
        CloseCaught := E.Message = 'simulated Rust disposal failure';
    end;
    Writeln('OBS explicit_close caught=', Ord(CloseCaught),
      ' handle_live=', Ord(Owner.HandleLive),
      ' newinstance=', NewInstanceCount, ' freeinstance=', FreeInstanceCount,
      ' destroy=', DestroyCount, ' dispose=', HandleDisposeCount);
    Require(CloseCaught and not Owner.HandleLive,
      'explicit Close reports failure after consuming the handle');
  finally
    Owner.Free;
    Owner := nil;
  end;
  Require((NewInstanceCount = 1) and (FreeInstanceCount = 1),
    'explicit Close allocation and FreeInstance balance');
  Require((DestroyCount = 1) and (HandleDisposeCount = 1),
    'explicit Close failure is not disposed twice');
end;

begin
  try
    RunNormalReentry;
    RunPrimaryExceptionReentry;
    RunExplicitCloseFailure;
    Writeln('PASS native owner reentry per_case_newinstance=1 per_case_freeinstance=1 deferred_destroy=1 handle_dispose=1 callback_primary=true destroy_diagnostic_contained=true explicit_close_consumed=true busy_method_rejected=true busy_close_rejected=true');
  except
    on E: Exception do
    begin
      Writeln('FAIL native owner reentry: ', E.ClassName, ': ', E.Message);
      Halt(1);
    end;
  end;
end.
