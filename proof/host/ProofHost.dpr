program ProofHost;

{$APPTYPE CONSOLE}
{$WARN SYMBOL_PLATFORM OFF}

uses
  System.SysUtils,
  System.Generics.Collections,
  System.Generics.Defaults,
  ProofStartupDiagnostics,
  InteroptopusDelphiProof;

type
  ECallbackProbe = class(Exception);
  EPrimaryLifecycle = class(Exception);
  TCallbackProbe = class
  public
    function Invoke(Input: Cardinal; Data: Pointer): Cardinal;
    function InvokeR8(Input: Cardinal; Data: Pointer): R8;
    function InvokeCurrency(Input: Cardinal; Data: Pointer): Currency;
    class function InvokeRaw(Input: Cardinal; Context: Pointer): Cardinal; static; cdecl;
    function InvokePairFirst(Input: Cardinal; Data: Pointer): Cardinal;
    function InvokePairSecond(Input: Cardinal; Data: Pointer): Cardinal;
    procedure InvokeServiceCreation(Input: Cardinal; Data: Pointer);
  end;

var
  V1: R1;
  V2: R2;
  V3: R3;
  V4: R4;
  V5: R5;
  V6: R6;
  V7: R7;
  V12: R12;
  V16: R16;
  V24: R24;
  V32: R32;
  V8: R8;
  PairValue: Pair;
  FloatValue: FloatPair;
  FixedValue: FixedArray;
  FieldlessValue: Fieldless;
  PayloadValue: Payload;
  Handle: Pointer;
  CurrencyValue: Currency;
  DateValue: TDateTime;
  ByteBoolValue: ByteBool;
  WordBoolValue: WordBool;
  LongBoolValue: LongBool;
  PackedValue: PackedRecord;
  TransparentValue: TransparentRecord;
  AlignedValue: AlignedRecord;
  PrimitiveValue: Primitives;
  PrimitiveResult: Primitives;
  BitsValue: SameBitsRecord;
  SliceValue: Slice_u8_;
  SliceMutValue: SliceMut_u8_;
  OptionValue: Option_u32_;
  ResultValue: Result_u32__IxError_;
  ResultStringValue: TManaged_Result_String__IxError_;
  ResultWireValue: TManaged_Result_Wire_WireNested___IxError_;
  ServiceValue: Result__const_T__IxError_;
  CallbackCtorResult: TCallbackCtorServiceResult_callback_ctor_service_create;
  CallbackCtorObject: TCallbackCtorService;
  CallbackValue: ProofCallback;
  ReturningCallbackValue: ReturningCallback;
  PairFirstMethodValue: ReturningCallbackMethod;
  PairSecondMethodValue: ReturningCallbackMethod;
  ReturningMethodValue: ReturningCallbackMethod;
  NamedR8MethodValue: NamedR8CallbackMethod;
  NamedCurrencyMethodValue: NamedCurrencyCallbackMethod;
  ServiceCreationCallbackValue: ServiceCreationCallbackMethod;
  UniqueZstResultA, UniqueZstResultB: TUniqueZstServiceResult_unique_zst_service_create;
  SharedZstResultA, SharedZstResultB: TSharedZstServiceResult_shared_zst_service_create;
  UniqueZstA, UniqueZstB: TUniqueZstService;
  SharedZstA, SharedZstB, SharedZstObject: TSharedZstService;
  CallbackSeen: Cardinal;
  CallbackInvocationCount: Cardinal;
  PairSecondInvocationCount: Cardinal;
  DestructorSeen: Cardinal;
  DestructorContextSeen: Pointer;
  CallbackDataSeen: Pointer;
  CallbackRaises, CallbackNested, CallbackNestedRaises, CallbackNestedActive: Boolean;
  NamedCallbackRaises: Boolean;
  ServiceCreationCallbackRaises: Boolean;
  ServiceCreationCallbackReentry: Boolean;
  ServiceCreationCallbackFreeOwner: Boolean;
  ServiceCreationCallbackReentryCallbackCtor: Boolean;
  ServiceCreationCallbackFreeCallbackCtor: Boolean;
  ServiceCreationMethodBlocked, ServiceCreationCloseBlocked: Boolean;
  NamedCallbackTag: Cardinal;
  TextValue, TextClone: TRustUtf8String;
  TextBytes: UTF8String;
  VecValue: Vec_u32_;
  VecInput: array[0..2] of Cardinal;
  Bytes: array[0..2] of Byte;
  WireData: PByte;
  WireLen, WireCapacity: Integer;
  WireValue: Wire_u32_;
  Tag: Cardinal;
  ManagedBytes: TArray<Byte>;
  ManagedText: UnicodeString;
  ManagedVec: TArray<Cardinal>;
  ManagedI32Vec: TArray<Integer>;
  ManagedSignedVec: TArray<Integer>;
  ManagedOption: Option_String;
  ManagedMap, ManagedMapOut: TDictionary<UnicodeString, TArray<Integer>>;
  ManagedMapValues: TArray<Integer>;
  ManagedVecMap, ManagedVecMapOut: TArray<TDictionary<UnicodeString, Integer>>;
  OuterRecordMap, OuterRecordMapOut: TDictionary<TWire_OuterRecordKey, Integer>;
  OuterKey1, OuterKey2: TWire_OuterRecordKey;
  NestedMap, NestedMapOut: TDictionary<UnicodeString, TDictionary<UnicodeString, Integer>>;
  InnerMap, InnerMapOut: TDictionary<UnicodeString, Integer>;
  RecordMap, RecordMapOut: TDictionary<TWire_RecordKey, Integer>;
  Key1, Key2: TWire_RecordKey;
  FoundValue: Integer;
  NestedValue: TWire_WireNested;
  BitsWireValue: TWire_WireSameBits;
  ServiceResult: TProbeServiceResult_probe_service_create;
  WorldResult: TProbeServiceResult_probe_service_world;
  FromInputResult: TProbeServiceResult_probe_service_from_input;
  ServiceObject: TProbeService;
  CallbackProbeInstance: TCallbackProbe;
  SavedMemoryManager: TMemoryManagerEx;
  TrackedMemoryBalance: NativeInt;
  FailGetMemSize: NativeInt;
  FailGetMemHits: Integer;
  FailGetMemOrdinal: Integer;
  RustAllocationCountAtFailure: Integer;
  ObserveGetMem: Boolean;
  GetMemObservedCount: Integer;
  GetMemObservedSizes: array[0..31] of NativeInt;
  GetMemObservedRustCounts: array[0..31] of Integer;
  ExpectedOutOfMemory: EOutOfMemory;
  MalformedRaised: Boolean;

function AddOne(Input: Cardinal): Cardinal; cdecl;
begin
  Result := Input + 1;
end;

procedure RecordValue(Input: Cardinal); cdecl;
begin
  CallbackSeen := Input;
end;

procedure NamedCallback(Input: Cardinal; Context: Pointer); cdecl;
begin
  PCardinal(Context)^ := Input;
end;

function TCallbackProbe.Invoke(Input: Cardinal; Data: Pointer): Cardinal;
begin
  Inc(CallbackInvocationCount);
  CallbackDataSeen := Data;
  if CallbackRaises or (CallbackNestedRaises and CallbackNestedActive) then
    raise ECallbackProbe.Create('callback probe failure');
  if CallbackNested and not CallbackNestedActive then
  begin
    CallbackNestedActive := True;
    try
      Result := proof_callback_drop_Managed(ReturningMethodValue, Input + 1);
    finally
      CallbackNestedActive := False;
    end;
    Exit;
  end;
  Result := Input + 1;
end;

function TCallbackProbe.InvokeR8(Input: Cardinal; Data: Pointer): R8;
begin
  if Input <> NamedCallbackTag then
    raise ECallbackProbe.Create('named callback tag mismatch');
  if NamedCallbackRaises then
    raise ECallbackProbe.Create('named callback probe failure');
  Result.bytes[0] := $44;
  Result.bytes[1] := $33;
  Result.bytes[2] := $22;
  Result.bytes[3] := $11;
  Result.bytes[4] := $A5;
  Result.bytes[5] := $5A;
  Result.bytes[6] := $C3;
  Result.bytes[7] := $3C;
end;

function TCallbackProbe.InvokeCurrency(Input: Cardinal; Data: Pointer): Currency;
begin
  if Input <> NamedCallbackTag then
    raise ECallbackProbe.Create('named callback tag mismatch');
  if NamedCallbackRaises then
    raise ECallbackProbe.Create('named callback probe failure');
  Result := -12345678901.2345;
end;

class function TCallbackProbe.InvokeRaw(Input: Cardinal; Context: Pointer): Cardinal;
begin
  Result := CallbackProbeInstance.Invoke(Input, Context);
end;

function TCallbackProbe.InvokePairFirst(Input: Cardinal; Data: Pointer): Cardinal;
begin
  Inc(CallbackInvocationCount);
  CallbackDataSeen := Data;
  raise ECallbackProbe.Create('callback probe failure');
end;

function TCallbackProbe.InvokePairSecond(Input: Cardinal; Data: Pointer): Cardinal;
begin
  Inc(PairSecondInvocationCount);
  CallbackDataSeen := Data;
  raise ECallbackProbe.Create('second callback should be suppressed');
end;

procedure TCallbackProbe.InvokeServiceCreation(Input: Cardinal; Data: Pointer);
begin
{$IFDEF DELPHI_RUST_PANIC_BOUNDARY}
  Inc(CallbackInvocationCount);
  if ServiceCreationCallbackReentry then
  begin
    ServiceCreationMethodBlocked := False;
    ServiceCreationCloseBlocked := False;
    try
      SharedZstObject.WithMode(0);
    except
      on E: EDelphiRustService do
        ServiceCreationMethodBlocked := True;
    end;
    try
      SharedZstObject.Close;
    except
      on E: EDelphiRustService do
        ServiceCreationCloseBlocked := True;
    end;
  end;
  if ServiceCreationCallbackFreeOwner then
  begin
    SharedZstObject.Free;
    SharedZstObject := nil;
  end;
  if ServiceCreationCallbackReentryCallbackCtor then
  begin
    ServiceCreationMethodBlocked := False;
    ServiceCreationCloseBlocked := False;
    try
      CallbackCtorObject.GetInput;
    except
      on E: EDelphiRustService do
        ServiceCreationMethodBlocked := True;
    end;
    try
      CallbackCtorObject.Close;
    except
      on E: EDelphiRustService do
        ServiceCreationCloseBlocked := True;
    end;
  end;
  if ServiceCreationCallbackFreeCallbackCtor then
  begin
    CallbackCtorObject.Free;
    CallbackCtorObject := nil;
  end;
  if ServiceCreationCallbackRaises then
    raise ECallbackProbe.Create('service creation callback failure');
{$ELSE}
  Inc(CallbackInvocationCount);
{$ENDIF}
end;

procedure CallbackDestructor(Context: Pointer); cdecl;
begin
  DestructorContextSeen := Context;
  Inc(DestructorSeen);
end;

function TrackedGetMem(Size: NativeInt): Pointer;
begin
  if ObserveGetMem then
  begin
    if GetMemObservedCount < Length(GetMemObservedSizes) then
    begin
      GetMemObservedSizes[GetMemObservedCount] := Size;
      GetMemObservedRustCounts[GetMemObservedCount] := RustAllocationCount;
    end;
    Inc(GetMemObservedCount);
  end;
  if (FailGetMemSize <> 0) and (Size = FailGetMemSize) then
  begin
    Inc(FailGetMemHits);
    if FailGetMemHits = FailGetMemOrdinal then
    begin
      RustAllocationCountAtFailure := RustAllocationCount;
      FailGetMemSize := 0;
      OutOfMemoryError;
    end;
  end;
  Result := SavedMemoryManager.GetMem(Size);
  if Result <> nil then
    Inc(TrackedMemoryBalance);
end;

function TrackedAllocMem(Size: NativeInt): Pointer;
begin
  Result := SavedMemoryManager.AllocMem(Size);
  if Result <> nil then
    Inc(TrackedMemoryBalance);
end;

function TrackedFreeMem(Block: Pointer): Integer;
begin
  Result := SavedMemoryManager.FreeMem(Block);
  if (Block <> nil) and (Result = 0) then
    Dec(TrackedMemoryBalance);
end;

function TrackedReallocMem(Block: Pointer; Size: NativeInt): Pointer;
begin
  Result := SavedMemoryManager.ReallocMem(Block, Size);
  if (Block = nil) and (Result <> nil) then
    Inc(TrackedMemoryBalance)
  else if (Block <> nil) and (Size = 0) and (Result = nil) then
    Dec(TrackedMemoryBalance);
end;

procedure Require(Condition: Boolean; const Name: string); forward;

procedure RequireMalformedWireCleanup;
var
  Manager: TMemoryManagerEx;
  RestoredManager: TMemoryManagerEx;
  Probe: Pointer;
  FreshNestedValue: TWire_WireNested;
  FreshNestedMapOut: TDictionary<UnicodeString, TDictionary<UnicodeString, Integer>>;
  FreshVecMapOut: TArray<TDictionary<UnicodeString, Integer>>;
begin
  GetMemoryManager(SavedMemoryManager);
  Manager := SavedMemoryManager;
  Manager.GetMem := TrackedGetMem;
  Manager.AllocMem := TrackedAllocMem;
  Manager.FreeMem := TrackedFreeMem;
  Manager.ReallocMem := TrackedReallocMem;
  TrackedMemoryBalance := 0;
  FailGetMemSize := 0;
  FailGetMemHits := 0;
  FailGetMemOrdinal := 0;
  MalformedRaised := False;
  ExpectedOutOfMemory := nil;
  try
    OutOfMemoryError;
  except
    on E: EOutOfMemory do
      ExpectedOutOfMemory := E;
  end;
  Require(ExpectedOutOfMemory <> nil, 'standard OutOfMemoryError setup');
  SetMemoryManager(Manager);
  try
    GetMem(Probe, 1);
    Require(Probe <> nil, 'tracked GetMem positive control setup');
    Require(TrackedMemoryBalance = 1, 'tracked GetMem positive control');
    SavedMemoryManager.FreeMem(Probe);
    Require(TrackedMemoryBalance = 1, 'untracked FreeMem negative control');
    TrackedMemoryBalance := 0;
    Probe := AllocMem(1);
    Require(Probe <> nil, 'tracked AllocMem positive control setup');
    Require(TrackedMemoryBalance = 1, 'tracked AllocMem positive control');
    SavedMemoryManager.FreeMem(Probe);
    Require(TrackedMemoryBalance = 1, 'untracked AllocMem cleanup negative control');
    TrackedMemoryBalance := 0;
    try
      FreshNestedValue := proof_wire_malformed_Managed;
    except
      on E: EInvalidOp do
        MalformedRaised := (E.Message = 'Malformed Rust Wire buffer');
    end;
    Writeln('DELPHI malformed Wire allocation balance actual=', TrackedMemoryBalance);
    Require(MalformedRaised, 'malformed Wire diagnostic under tracker');
    Require(TrackedMemoryBalance = 0, 'malformed Wire Delphi cleanup');
    TrackedMemoryBalance := 0;
{$IFDEF DELPHI_RUST_PANIC_BOUNDARY}
    MalformedRaised := False;
    try
      FreshNestedValue := proof_panic_boundary_wire_malformed(False);
    except
      on E: EInvalidOp do
        MalformedRaised := (E.Message = 'Malformed Rust Wire buffer');
    end;
    Writeln('DELPHI panic-boundary malformed Wire allocation balance actual=', TrackedMemoryBalance);
    Require(MalformedRaised, 'panic-boundary malformed Wire decode diagnostic');
    Require(TrackedMemoryBalance = 0, 'panic-boundary malformed Wire Delphi cleanup');
    TrackedMemoryBalance := 0;
{$ENDIF}
    MalformedRaised := False;
    try
      FreshNestedMapOut := proof_wire_nested_map_malformed_Managed;
    except
      on E: EInvalidOp do
        MalformedRaised := (E.Message = 'Malformed Rust Wire buffer');
    end;
    Writeln('DELPHI malformed nested map allocation balance actual=', TrackedMemoryBalance);
    Require(MalformedRaised, 'malformed nested map diagnostic');
    Require(TrackedMemoryBalance = 0, 'malformed nested map Delphi cleanup');
    proof_wire_vec_map_prepare;
    Require(TrackedMemoryBalance > 0, 'prepared Vec map output allocation tracked');
    FailGetMemSize := TDictionary<UnicodeString, Integer>.InstanceSize;
    FailGetMemOrdinal := 2;
    FailGetMemHits := 0;
    MalformedRaised := False;
    try
      FreshVecMapOut := proof_wire_vec_map_output_Managed;
    except
      on E: EOutOfMemory do
        MalformedRaised := (E = ExpectedOutOfMemory);
    end;
    Require(MalformedRaised, 'Vec map nested allocation failure');
    Require(FailGetMemHits = 2, 'Vec map second dictionary allocation failure');
    Writeln('DELPHI Vec map allocation balance actual=', TrackedMemoryBalance, ' failhits=', FailGetMemHits);
    Require(TrackedMemoryBalance = 0, 'Vec map nested allocation cleanup');
    FailGetMemSize := 0;
    FailGetMemOrdinal := 0;
  finally
    SetMemoryManager(SavedMemoryManager);
  end;
  GetMemoryManager(RestoredManager);
  Require(CompareMem(@RestoredManager, @SavedMemoryManager, SizeOf(TMemoryManagerEx)),
    'Delphi memory manager restored');
  Writeln('DELPHI malformed wire allocation balance=', TrackedMemoryBalance);
end;

procedure Require(Condition: Boolean; const Name: string);
begin
  if not Condition then
    raise Exception.Create('Raw assertion failed: ' + Name);
end;

function PatternOK(Value: Pointer; Count: NativeInt): Boolean;
var
  Index: NativeInt;
  Bytes: PByte;
begin
  Bytes := PByte(Value);
  Result := True;
  for Index := 0 to Count - 1 do
    if Bytes[Index] <> Byte(40 + Index) then
      Exit(False);
end;

procedure FillPattern(Value: Pointer; Count: NativeInt);
var
  Index: NativeInt;
  Bytes: PByte;
begin
  Bytes := PByte(Value);
  for Index := 0 to Count - 1 do
    Bytes[Index] := Byte(40 + Index);
end;

{$IFDEF DELPHI_RUST_PANIC_BOUNDARY}
procedure CheckGeneratedPanicBoundaryCase(Input: Integer; ExpectedStatus: Cardinal;
  const ExpectedText: string; ExpectedRequired: UInt64; Control: string = '');
var
  Caught, Finalized, ExpectedFinalized: Boolean;
  ActualStatus, ActualWritten, ExpectedWritten: Cardinal;
  ActualRequired, GuardBefore, PayloadBefore: UInt64;
  ActualText, Text: string;
begin
  Caught := False;
  Finalized := False;
  ExpectedFinalized := True;
  ActualStatus := 0;
  ActualWritten := 0;
  ActualRequired := 0;
  ActualText := '';
  GuardBefore := proof_panic_boundary_guard_drops;
  PayloadBefore := proof_panic_boundary_payload_drops;
  ExpectedWritten := Cardinal(Length(TEncoding.UTF8.GetBytes(ExpectedText)));
  if ExpectedWritten > 1024 then ExpectedWritten := 1024;
  if ExpectedRequired > 1024 then Text := Copy(ExpectedText, 1, 1024) else Text := ExpectedText;
  if Control = 'text' then Text := Text + ' wrong';
  if Control = 'status' then Inc(ExpectedStatus);
  if Control = 'finally' then ExpectedFinalized := False;
  if Control = 'payload' then Inc(PayloadBefore);
  try
    try
      proof_panic_boundary(Input);
    except
      on E: EDelphiRustPanic do
      begin
        Caught := True;
        ActualStatus := E.Status;
        ActualWritten := E.Written;
        ActualRequired := E.Required;
        ActualText := E.Message;
      end;
      on E: Exception do
        raise Exception.Create('wrong translated exception class=' + E.ClassName);
    end;
  finally
    Finalized := True;
  end;
  Require(Caught, 'panic boundary exception caught');
  Require(ActualText = Text, 'panic boundary diagnostic text');
  Require((ActualStatus = ExpectedStatus) and (ActualWritten = ExpectedWritten) and
    (ActualRequired = ExpectedRequired), 'panic boundary diagnostic status/lengths');
  Require(Finalized = ExpectedFinalized, 'panic boundary finally');
  Require(proof_panic_boundary_guard_drops = GuardBefore + 1, 'panic boundary Rust guard cleanup');
  Require(proof_panic_boundary_payload_drops = PayloadBefore + Ord(Input = 3),
    'panic boundary Rust payload cleanup');
  Require(not proof_panic_boundary_is_panicking, 'panic boundary Rust state reset');
end;

procedure CheckGeneratedU32Forwarding;
const
  U0: Cardinal = 0;
  UMaxSigned: Cardinal = 2147483647;
  UHighBit: Cardinal = 2147483648;
  UMax: Cardinal = 4294967295;
begin
  {$R+}{$Q+}
  Require(proof_panic_boundary_unsigned(U0) = 101,
    'u32 forwarding preserves zero');
  Require(proof_panic_boundary_unsigned(UMaxSigned) = 202,
    'u32 forwarding preserves 2147483647');
  Require(proof_panic_boundary_unsigned(UHighBit) = 303,
    'u32 forwarding preserves 2147483648 as unsigned');
  Require(proof_panic_boundary_mixed(-7, UHighBit, 11, UMax, -13) = 81357,
    'mixed u32 forwarding preserves argument order and unsigned values');
  {$R-}{$Q-}
end;

procedure CheckGeneratedU32ForwardingControl;
const
  UHighBit: Cardinal = 2147483648;
begin
  {$R+}{$Q+}
  Require(proof_panic_boundary_unsigned(UHighBit) = 202,
    'u32 forwarding preserves 2147483648 as unsigned');
  {$R-}{$Q-}
end;

procedure CheckGeneratedU32BoundaryCases;
const
  U0: Cardinal = 0;
  UMaxSigned: Cardinal = 2147483647;
  UHighBit: Cardinal = 2147483648;
  UMax: Cardinal = 4294967295;
var
  CallsBefore, GuardBefore, PayloadBefore: Cardinal;
  UnitBefore, UnitGuardBefore, UnitPayloadBefore: Cardinal;
  Value: Integer;
  Buffer: array[0..63] of Byte;
  Written, Status: Cardinal;
  Required: UInt64;
  Caught: Boolean;
begin
  {$R+}{$Q+}
  CheckGeneratedU32Forwarding;
  CallsBefore := proof_panic_boundary_arity_calls;
  GuardBefore := proof_panic_boundary_guard_drops;
  PayloadBefore := proof_panic_boundary_payload_drops;
  Require(proof_panic_boundary_unsigned(U0) = 101, 'u32 normal call after forwarding proof');
  Require(proof_panic_boundary_unsigned(UMaxSigned) = 202, 'u32 signed boundary normal result');
  Require(proof_panic_boundary_unsigned(UHighBit) = 303, 'u32 high-bit normal result');
  Require(proof_panic_boundary_arity_calls = CallsBefore + 3, 'u32 normal bodies each called once');

  Value := 777;
  FillChar(Buffer, SizeOf(Buffer), 0);
  Written := High(Cardinal);
  Required := High(UInt64);
  Status := proof_panic_boundary_unsigned_PanicRaw(UMax, @Value, @Buffer[0],
    SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and (Value = 777) and (Written = 26) and (Required = 26),
    'u32 raw panic preserves result sentinel and reports bounded payload');
  Require(proof_panic_boundary_arity_calls = CallsBefore + 4, 'u32 raw panic body called once');
  Require(proof_panic_boundary_guard_drops = GuardBefore + 4, 'u32 panic guard cleanup');
  Require(proof_panic_boundary_payload_drops = PayloadBefore + 1, 'u32 panic payload cleanup');
  Require(proof_panic_boundary_unsigned(UHighBit) = 303, 'u32 normal call succeeds after panic');
  Require(proof_panic_boundary_arity_calls = CallsBefore + 5, 'u32 recovery body called once');

  Caught := False;
  try
    proof_panic_boundary_mixed(9, UMax, 7, UHighBit, 5);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'mixed u32 panic follows order-sensitive body');
  Require(proof_panic_boundary_arity_calls = CallsBefore + 6, 'mixed u32 panic body called once');
  Require(proof_panic_boundary_mixed(-7, UHighBit, 11, UMax, -13) = 81357,
    'mixed u32 normal call succeeds after panic');
  Require(proof_panic_boundary_arity_calls = CallsBefore + 7, 'mixed u32 recovery body called once');

  UnitBefore := proof_panic_boundary_unit_calls;
  UnitGuardBefore := proof_panic_boundary_unit_guard_drops;
  UnitPayloadBefore := proof_panic_boundary_unit_payload_drops;
  proof_panic_boundary_unit_unsigned(U0);
  Require(proof_panic_boundary_unit_calls = UnitBefore + 1, 'unit u32 zero body called once');
  Require(proof_panic_boundary_unit_last = 1000, 'unit u32 zero preserved');
  proof_panic_boundary_unit_unsigned(UMaxSigned);
  Require(proof_panic_boundary_unit_calls = UnitBefore + 2, 'unit u32 signed boundary body called once');
  Require(proof_panic_boundary_unit_last = 1001, 'unit u32 2147483647 preserved');
  proof_panic_boundary_unit_unsigned(UHighBit);
  Require(proof_panic_boundary_unit_calls = UnitBefore + 3, 'unit u32 high-bit body called once');
  Require(proof_panic_boundary_unit_last = 1002, 'unit u32 2147483648 preserved');
  proof_panic_boundary_unit_unsigned(UMax);
  Require(proof_panic_boundary_unit_calls = UnitBefore + 4, 'unit u32 maximum body called once');
  Require(proof_panic_boundary_unit_last = 1003, 'unit u32 4294967295 preserved');
  proof_panic_boundary_unit_mixed(-7, UHighBit, 11, UMax, -13);
  Require(proof_panic_boundary_unit_calls = UnitBefore + 5, 'unit mixed u32 body called once');
  Require(proof_panic_boundary_unit_last = 81357, 'unit mixed u32 argument order preserved');

  Caught := False;
  try
    proof_panic_boundary_unit_mixed(9, UMax, 7, UHighBit, 5);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'unit mixed u32 panic follows order-sensitive body');
  Require(proof_panic_boundary_unit_calls = UnitBefore + 6, 'unit u32 panic body called once');
  Require(proof_panic_boundary_unit_guard_drops = UnitGuardBefore + 6, 'unit u32 panic guard cleanup');
  Require(proof_panic_boundary_unit_payload_drops = UnitPayloadBefore + 1, 'unit u32 panic payload cleanup');
  proof_panic_boundary_unit_mixed(-7, UHighBit, 11, UMax, -13);
  Require(proof_panic_boundary_unit_calls = UnitBefore + 7, 'unit u32 recovery body called once');
  Require(proof_panic_boundary_unit_last = 81357, 'unit u32 normal call succeeds after panic');
  {$R-}{$Q-}
  Writeln('PASS generated u32 panic boundary values=0,2147483647,2147483648,4294967295 mixed_order=true raw_sentinel=true single_call=true payload_drop=true');
end;

procedure CheckGeneratedPanicProtocolCase(Mode: Integer);
var
  Caught, Finalized: Boolean;
begin
  Caught := False;
  Finalized := False;
  try
    try
      proof_panic_boundary_protocol(Mode);
    except
      on E: EDelphiRustPanicProtocol do
        Caught := True;
      on E: EDelphiRustPanic do
        raise Exception.Create('malformed panic response became a diagnostic exception');
      on E: Exception do
        raise Exception.Create('malformed panic response raised ' + E.ClassName);
    end;
  finally
    Finalized := True;
  end;
  Require(Caught, 'malformed panic response protocol exception');
  Require(Finalized, 'malformed panic response finally');
end;

procedure CheckGeneratedPanicUnitCase(IsPair: Boolean);
var
  Caught, Finalized: Boolean;
  ActualStatus, ActualWritten: Cardinal;
  ActualRequired: UInt64;
  CallsBefore, GuardBefore, PayloadBefore: Cardinal;
  RequiredLength: UInt64;
  ActualText, ExpectedText: string;
begin
  Caught := False;
  Finalized := False;
  ActualStatus := 0;
  ActualWritten := 0;
  ActualRequired := 0;
  ActualText := '';
  CallsBefore := proof_panic_boundary_unit_calls;
  GuardBefore := proof_panic_boundary_unit_guard_drops;
  PayloadBefore := proof_panic_boundary_unit_payload_drops;
  if IsPair then
    ExpectedText := 'ordered unit pair diagnostic'
  else
    ExpectedText := '<non-string panic payload>';
  RequiredLength := UInt64(Length(TEncoding.UTF8.GetBytes(ExpectedText)));
  try
    try
      if IsPair then
        proof_panic_boundary_unit_pair(9, 4)
      else
        proof_panic_boundary_unit_zero_panic;
    except
      on E: EDelphiRustPanic do
      begin
        Caught := True;
        ActualStatus := E.Status;
        ActualWritten := E.Written;
        ActualRequired := E.Required;
        ActualText := E.Message;
      end;
      on E: Exception do
        raise Exception.Create('wrong unit panic exception class=' + E.ClassName);
    end;
  finally
    Finalized := True;
  end;
  Require(Caught, 'unit panic boundary exception caught');
  if IsPair then
    Require(ActualStatus = 1, 'unit string panic status')
  else
    Require(ActualStatus = 3, 'unit opaque-payload panic status');
  Require((ActualText = ExpectedText) and
    (ActualWritten = Cardinal(Length(TEncoding.UTF8.GetBytes(ExpectedText)))) and
    (ActualRequired = RequiredLength), 'unit panic diagnostic text and lengths');
  Require(Finalized, 'unit panic boundary finally');
  Require(proof_panic_boundary_unit_calls = CallsBefore + 1, 'unit panic boundary called once');
  Require(proof_panic_boundary_unit_guard_drops = GuardBefore + 1, 'unit panic guard cleanup');
  Require(proof_panic_boundary_unit_payload_drops = PayloadBefore + Ord(not IsPair),
    'unit panic payload cleanup');
  Require(not proof_panic_boundary_is_panicking, 'unit panic state reset');
end;

procedure CheckGeneratedPanicUnitProtocolCase(Mode: Integer);
var
  Caught, Finalized: Boolean;
  CallsBefore, ProtocolCallsBefore: Cardinal;
begin
  Caught := False;
  Finalized := False;
  CallsBefore := proof_panic_boundary_unit_calls;
  ProtocolCallsBefore := proof_panic_boundary_unit_protocol_calls;
  try
    try
      proof_panic_boundary_unit_protocol(Mode);
    except
      on E: EDelphiRustPanicProtocol do
        Caught := True;
      on E: EDelphiRustPanic do
        raise Exception.Create('malformed unit panic response became a diagnostic exception');
      on E: Exception do
        raise Exception.Create('malformed unit panic response raised ' + E.ClassName);
    end;
  finally
    Finalized := True;
  end;
  Require(Caught, 'malformed unit panic response protocol exception');
  Require(Finalized, 'malformed unit panic response finally');
  Require(proof_panic_boundary_unit_protocol_calls = ProtocolCallsBefore + 1,
    'malformed unit protocol fixture called once');
  Require(proof_panic_boundary_unit_calls = CallsBefore, 'malformed unit protocol did not invoke body');
end;

function ScalarF32Bits(const Value: Single): Cardinal;
begin
  Move(Value, Result, SizeOf(Result));
end;

function ScalarF64Bits(const Value: Double): UInt64;
begin
  Move(Value, Result, SizeOf(Result));
end;

function ScalarF32FromBits(const Bits: Cardinal): Single;
begin
  Move(Bits, Result, SizeOf(Result));
end;

function ScalarF64FromBits(const Bits: UInt64): Double;
begin
  Move(Bits, Result, SizeOf(Result));
end;

function ScalarF32IsNanAfterBoundary(const Value: Single): Boolean;
var
  Bits: Cardinal;
begin
  Bits := ScalarF32Bits(proof_panic_boundary_scalar_f32(Value));
  Result := ((Bits and $7F800000) = $7F800000) and ((Bits and $007FFFFF) <> 0);
end;

function ScalarF64IsNanAfterBoundary(const Value: Double): Boolean;
var
  Bits: UInt64;
begin
  Bits := ScalarF64Bits(proof_panic_boundary_scalar_f64(Value));
  Result := ((Bits and $7FF0000000000000) = $7FF0000000000000) and
    ((Bits and $000FFFFFFFFFFFFF) <> 0);
end;

procedure CheckGeneratedScalarBoundaryCases;
const
  U8Max: Byte = 255;
  U16Max: Word = 65535;
  U32High: Cardinal = 2147483648;
  U32Max: Cardinal = 4294967295;
  U64High: UInt64 = $8000000000000000;
  U64Max: UInt64 = $FFFFFFFFFFFFFFFF;
  USizeHigh: NativeUInt = NativeUInt(1) shl (SizeOf(NativeUInt) * 8 - 1);
  USizeMax: NativeUInt = High(NativeUInt);
  I64Min: Int64 = Low(Int64);
  ISizeMin: NativeInt = Low(NativeInt);
var
  CallsBefore, MixedBefore, PanicBefore, GuardBefore, PayloadBefore: Cardinal;
  UnitBefore, UnitPanicBefore, UnitGuardBefore, UnitPayloadBefore: Cardinal;
  Status, Written: Cardinal;
  Required: UInt64;
  Buffer: array[0..63] of Byte;
  B: Boolean; BSentinel: Boolean;
  V8: Byte; V8Sentinel: Byte;
  V16: Word; V16Sentinel: Word;
  V32: Cardinal; V32Sentinel: Cardinal;
  V64: UInt64; V64Sentinel: UInt64;
  VSize: NativeUInt; VSizeSentinel: NativeUInt;
  I8: ShortInt; I8Sentinel: ShortInt;
  I16: SmallInt; I16Sentinel: SmallInt;
  I32: Integer; I32Sentinel: Integer;
  I64: Int64; I64Sentinel: Int64;
  ISize: NativeInt; ISizeSentinel: NativeInt;
  F32, F32Sentinel: Single;
  F64, F64Sentinel: Double;
  DiagnosticHex: string;
  Diagnostic: AnsiString;
  I: Integer;
begin
  {$R+}{$Q+}
  CallsBefore := proof_panic_boundary_scalar_normal_calls;
  GuardBefore := proof_panic_boundary_scalar_guard_drops;
  Require(proof_panic_boundary_scalar_bool(False), 'scalar bool false input');
  Require(proof_panic_boundary_scalar_bool(True) = False, 'scalar bool true input');
  Require(proof_panic_boundary_scalar_u8(0) = U8Max, 'scalar u8 zero boundary');
  Require(proof_panic_boundary_scalar_u8(U8Max) = 0, 'scalar u8 maximum boundary');
  Require(proof_panic_boundary_scalar_u8(128) = 127, 'scalar u8 high-bit boundary');
  Require(proof_panic_boundary_scalar_u16(0) = U16Max, 'scalar u16 zero boundary');
  Require(proof_panic_boundary_scalar_u16(U16Max) = 0, 'scalar u16 maximum boundary');
  Require(proof_panic_boundary_scalar_u16(32768) = 32767, 'scalar u16 high-bit boundary');
  Require(proof_panic_boundary_scalar_u32(0) = U32Max, 'scalar u32 zero boundary');
  Require(proof_panic_boundary_scalar_u32(2147483647) = U32High, 'scalar u32 signed boundary');
  Require(proof_panic_boundary_scalar_u32(U32High) = 2147483647, 'scalar u32 forwarding preserves high-bit value');
  Require(proof_panic_boundary_scalar_u32(U32Max) = 0, 'scalar u32 maximum boundary');
  Require(proof_panic_boundary_scalar_u64(0) = U64Max, 'scalar u64 zero boundary');
  Require(proof_panic_boundary_scalar_u64(U64High) = U64High + 1, 'scalar u64 forwarding preserves high-bit value');
  Require(proof_panic_boundary_scalar_u64(U64Max) = 0, 'scalar u64 maximum boundary');
  Require(proof_panic_boundary_scalar_usize(0) = USizeMax, 'scalar usize zero boundary');
  Require(proof_panic_boundary_scalar_usize(USizeHigh) = USizeHigh + 1, 'scalar usize high-bit boundary');
  Require(proof_panic_boundary_scalar_usize(USizeMax) = 0, 'scalar usize maximum boundary');
  Require(proof_panic_boundary_scalar_i8(Low(ShortInt)) = High(ShortInt), 'scalar i8 minimum boundary');
  Require(proof_panic_boundary_scalar_i8(High(ShortInt)) = Low(ShortInt), 'scalar i8 maximum boundary');
  Require(proof_panic_boundary_scalar_i16(Low(SmallInt)) = High(SmallInt), 'scalar i16 minimum boundary');
  Require(proof_panic_boundary_scalar_i16(High(SmallInt)) = Low(SmallInt), 'scalar i16 maximum boundary');
  Require(proof_panic_boundary_scalar_i32(Low(Integer)) = High(Integer), 'scalar i32 minimum boundary');
  Require(proof_panic_boundary_scalar_i32(High(Integer)) = Low(Integer), 'scalar i32 maximum boundary');
  Require(proof_panic_boundary_scalar_i64(I64Min) = High(Int64), 'scalar i64 minimum boundary');
  Require(proof_panic_boundary_scalar_i64(High(Int64)) = I64Min, 'scalar i64 maximum boundary');
  Require(proof_panic_boundary_scalar_isize(ISizeMin) = High(NativeInt), 'scalar isize minimum boundary');
  Require(proof_panic_boundary_scalar_isize(High(NativeInt)) = ISizeMin, 'scalar isize maximum boundary');

  Require(ScalarF32Bits(proof_panic_boundary_scalar_f32(1.0)) = $3F800001,
    'scalar f32 adjacent finite value');
  Require(ScalarF32Bits(proof_panic_boundary_scalar_f32(ScalarF32FromBits(0))) = $80000000,
    'scalar f32 signed zero');
  Require(ScalarF32Bits(proof_panic_boundary_scalar_f32(ScalarF32FromBits($80000000))) = 0,
    'scalar f32 negative zero');
  Require(ScalarF32Bits(proof_panic_boundary_scalar_f32(ScalarF32FromBits($7F800000))) = $FF800000,
    'scalar f32 positive infinity');
  Require(ScalarF32Bits(proof_panic_boundary_scalar_f32(ScalarF32FromBits($FF800000))) = $7F800000,
    'scalar f32 negative infinity');
  Require(ScalarF32IsNanAfterBoundary(ScalarF32FromBits($7FC12345)),
    'scalar f32 NaN classification');
  Require(ScalarF64Bits(proof_panic_boundary_scalar_f64(1.0)) = $3FF0000000000001,
    'scalar f64 adjacent finite value');
  Require(ScalarF64Bits(proof_panic_boundary_scalar_f64(ScalarF64FromBits(0))) = $8000000000000000,
    'scalar f64 signed zero');
  Require(ScalarF64Bits(proof_panic_boundary_scalar_f64(ScalarF64FromBits($8000000000000000))) = 0,
    'scalar f64 negative zero');
  Require(ScalarF64Bits(proof_panic_boundary_scalar_f64(ScalarF64FromBits($7FF0000000000000))) = $FFF0000000000000,
    'scalar f64 positive infinity');
  Require(ScalarF64Bits(proof_panic_boundary_scalar_f64(ScalarF64FromBits($FFF0000000000000))) = $7FF0000000000000,
    'scalar f64 negative infinity');
  Require(ScalarF64IsNanAfterBoundary(ScalarF64FromBits($7FF8123456789ABC)),
    'scalar f64 NaN classification');
  MixedBefore := proof_panic_boundary_scalar_mixed_calls;
  Require(proof_panic_boundary_scalar_mixed(1.25, -123456789, -9.5,
    $8123456789ABCDEF, True, $A5, $1234, $89ABCDEF, $76543210,
    -101, -12345, -$0123456789ABCDEF, -1234567) = 324508639,
    'scalar mixed inputs preserve order across registers and stack');
  Require(proof_panic_boundary_scalar_mixed_calls = MixedBefore + 1,
    'scalar mixed body called once');
  Require(proof_panic_boundary_scalar_normal_calls = CallsBefore + 40,
    'scalar normal bodies each called once');
  Require(proof_panic_boundary_scalar_guard_drops = GuardBefore + 41,
    'scalar normal Rust guards each cleaned');

  UnitBefore := proof_panic_boundary_scalar_unit_calls;
  UnitGuardBefore := proof_panic_boundary_scalar_unit_guard_drops;
  proof_panic_boundary_scalar_unit_mixed(1.25, -123456789, -9.5,
    $8123456789ABCDEF, True, $A5, $1234, $89ABCDEF, $76543210,
    -101, -12345, -$0123456789ABCDEF, -1234567);
  Require(proof_panic_boundary_scalar_unit_calls = UnitBefore + 1,
    'scalar mixed unit body called once');
  Require(proof_panic_boundary_scalar_unit_last = 20261103,
    'scalar mixed unit inputs preserve order across registers and stack');
  Require(proof_panic_boundary_scalar_unit_guard_drops = UnitGuardBefore + 1,
    'scalar mixed unit Rust guard cleaned');

  PanicBefore := proof_panic_boundary_scalar_panic_calls;
  GuardBefore := proof_panic_boundary_scalar_guard_drops;
  PayloadBefore := proof_panic_boundary_scalar_payload_drops;
  FillChar(Buffer, SizeOf(Buffer), $A5);
  Written := High(Cardinal); Required := High(UInt64);
  B := True; BSentinel := B;
  Status := proof_panic_boundary_scalar_panic_bool_PanicRaw(@B, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  DiagnosticHex := '';
  I := 0;
  while (I < SizeOf(Buffer)) and (Cardinal(I) < Written) do
  begin
    if I <> 0 then DiagnosticHex := DiagnosticHex + ' ';
    DiagnosticHex := DiagnosticHex + IntToHex(Buffer[I], 2);
    Inc(I);
  end;
  Writeln('DIAG scalar bool raw status=', Status, ' B=$', IntToHex(Ord(B), 2),
    ' BSentinel=$', IntToHex(Ord(BSentinel), 2), ' written=', Written,
    ' required=', Required, ' diagnostic_hex=', DiagnosticHex);
  Diagnostic := '<non-string panic payload>';
  Require((Status = 3) and CompareMem(@B, @BSentinel, SizeOf(B)) and
    (Written = Length(Diagnostic)) and (Required = UInt64(Length(Diagnostic))) and
    CompareMem(@Buffer[0], PAnsiChar(Diagnostic), Length(Diagnostic)),
    'scalar bool panic preserves raw result sentinel and opaque diagnostic bytes');
  V8 := $A7; V8Sentinel := V8;
  Status := proof_panic_boundary_scalar_panic_u8_PanicRaw(@V8, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@V8, @V8Sentinel, SizeOf(V8)), 'scalar u8 panic preserves raw result sentinel');
  V16 := $A7B8; V16Sentinel := V16;
  Status := proof_panic_boundary_scalar_panic_u16_PanicRaw(@V16, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@V16, @V16Sentinel, SizeOf(V16)), 'scalar u16 panic preserves raw result sentinel');
  V32 := $A7B8C9DA; V32Sentinel := V32;
  Status := proof_panic_boundary_scalar_panic_u32_PanicRaw(@V32, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@V32, @V32Sentinel, SizeOf(V32)), 'scalar u32 panic preserves raw result sentinel');
  V64 := $A7B8C9DAE1F20314; V64Sentinel := V64;
  Status := proof_panic_boundary_scalar_panic_u64_PanicRaw(@V64, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@V64, @V64Sentinel, SizeOf(V64)), 'scalar u64 panic preserves raw result sentinel');
  VSize := USizeHigh + 41; VSizeSentinel := VSize;
  Status := proof_panic_boundary_scalar_panic_usize_PanicRaw(@VSize, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@VSize, @VSizeSentinel, SizeOf(VSize)), 'scalar usize panic preserves raw result sentinel');
  I8 := -73; I8Sentinel := I8;
  Status := proof_panic_boundary_scalar_panic_i8_PanicRaw(@I8, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@I8, @I8Sentinel, SizeOf(I8)), 'scalar i8 panic preserves raw result sentinel');
  I16 := -12345; I16Sentinel := I16;
  Status := proof_panic_boundary_scalar_panic_i16_PanicRaw(@I16, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@I16, @I16Sentinel, SizeOf(I16)), 'scalar i16 panic preserves raw result sentinel');
  I32 := -123456789; I32Sentinel := I32;
  Status := proof_panic_boundary_scalar_panic_i32_PanicRaw(@I32, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@I32, @I32Sentinel, SizeOf(I32)), 'scalar i32 panic preserves raw result sentinel');
  I64 := -$123456789ABCDEF; I64Sentinel := I64;
  Status := proof_panic_boundary_scalar_panic_i64_PanicRaw(@I64, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@I64, @I64Sentinel, SizeOf(I64)), 'scalar i64 panic preserves raw result sentinel');
  ISize := -123456789; ISizeSentinel := ISize;
  Status := proof_panic_boundary_scalar_panic_isize_PanicRaw(@ISize, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@ISize, @ISizeSentinel, SizeOf(ISize)), 'scalar isize panic preserves raw result sentinel');
  F32 := ScalarF32FromBits($3F123456); F32Sentinel := F32;
  Status := proof_panic_boundary_scalar_panic_f32_PanicRaw(@F32, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@F32, @F32Sentinel, SizeOf(F32)), 'scalar f32 panic preserves raw result sentinel');
  F64 := ScalarF64FromBits($3FE123456789ABCD); F64Sentinel := F64;
  Status := proof_panic_boundary_scalar_panic_f64_PanicRaw(@F64, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@F64, @F64Sentinel, SizeOf(F64)), 'scalar f64 panic preserves raw result sentinel');
  Require((Written = 26) and (Required = 26), 'scalar panic diagnostic lengths');
  Require(proof_panic_boundary_scalar_panic_calls = PanicBefore + 13,
    'each scalar panic body called once');
  Require(proof_panic_boundary_scalar_guard_drops = GuardBefore + 13,
    'each scalar panic Rust guard cleaned');
  Require(proof_panic_boundary_scalar_payload_drops = PayloadBefore + 13,
    'each scalar panic payload cleaned');
  Require(proof_panic_boundary_scalar_u64(U64High) = U64High + 1,
    'scalar normal recovery after typed panic calls');

  UnitBefore := proof_panic_boundary_scalar_unit_panic_calls;
  UnitGuardBefore := proof_panic_boundary_scalar_unit_guard_drops;
  UnitPayloadBefore := proof_panic_boundary_scalar_unit_payload_drops;
  try
    proof_panic_boundary_scalar_unit_panic;
    Require(False, 'scalar unit panic translated');
  except
    on E: EDelphiRustPanic do
      Require((E.Message = '<non-string panic payload>') and (E.Status = 3) and
        (E.Written = 26) and (E.Required = 26), 'scalar unit panic diagnostic');
  end;
  Require(proof_panic_boundary_scalar_unit_panic_calls = UnitBefore + 1,
    'scalar unit panic body called once');
  Require(proof_panic_boundary_scalar_unit_guard_drops = UnitGuardBefore + 1,
    'scalar unit panic Rust guard cleaned');
  Require(proof_panic_boundary_scalar_unit_payload_drops = UnitPayloadBefore + 1,
    'scalar unit panic payload cleaned');
  UnitBefore := proof_panic_boundary_scalar_unit_calls;
  proof_panic_boundary_scalar_unit_mixed(1.25, -123456789, -9.5,
    $8123456789ABCDEF, True, $A5, $1234, $89ABCDEF, $76543210,
    -101, -12345, -$0123456789ABCDEF, -1234567);
  Require(proof_panic_boundary_scalar_unit_calls = UnitBefore + 1,
    'scalar unit recovery after panic');
  Require(proof_panic_boundary_scalar_unit_last = 20261103,
    'scalar unit recovery retained ordered result');
  {$R-}{$Q-}
  Writeln('PASS generated scalar panic boundary values=13 mixed_order=true raw_sentinels=13 single_call=true guard_cleanup=true payload_cleanup=true recovery=true');
end;
procedure CheckGeneratedSameBitsAndPOD;
var
  BroadBefore, GuardBefore, PayloadBefore: Cardinal;
  Status, Written: Cardinal;
  Required: UInt64;
  Buffer: array[0..63] of Byte;
  CurrencySentinel: Currency;
  DateSentinel: TDateTime;
  ByteSentinel: ByteBool;
  WordSentinel: WordBool;
  LongSentinel: LongBool;
  BitsSentinel: SameBitsRecord;
  R1Sentinel: R1;
  R8Sentinel: R8;
  R12Sentinel: R12;
  R16Sentinel: R16;
  R24Sentinel: R24;
  R32Sentinel: R32;
  FixedSentinel: FixedArray;
  FieldlessSentinel: Fieldless;
  PayloadSentinel: Payload;
  OptionSentinel: Option_u32_;
  ResultSentinel: Result_u32__IxError_;
begin
  {$R+}{$Q+}
  BroadBefore := proof_panic_boundary_broad_calls;
  GuardBefore := proof_panic_boundary_broad_guard_drops;
  PayloadBefore := proof_panic_boundary_broad_payload_drops;
  CurrencyValue := -123.4567;
  CurrencyValue := proof_panic_boundary_samebits_currency(CurrencyValue, False);
  Require(PInt64(@CurrencyValue)^ = -1234550, 'Currency panic boundary preserves scale and bits');
  DateValue := 45200.25;
  DateValue := proof_panic_boundary_samebits_datetime(DateValue, False);
  Require(ScalarF64Bits(DateValue) = (ScalarF64Bits(45200.25) xor 1),
    'TDateTime panic boundary preserves exact bits');
  PByte(@ByteBoolValue)^ := 2;
  ByteBoolValue := proof_panic_boundary_samebits_byte_bool(ByteBoolValue, False);
  Require(PByte(@ByteBoolValue)^ = 3, 'ByteBool panic boundary preserves noncanonical bits');
  PWord(@WordBoolValue)^ := $1234;
  WordBoolValue := proof_panic_boundary_samebits_word_bool(WordBoolValue, False);
  Require(PWord(@WordBoolValue)^ = $9235, 'WordBool panic boundary preserves noncanonical bits');
  PCardinal(@LongBoolValue)^ := $12345678;
  LongBoolValue := proof_panic_boundary_samebits_long_bool(LongBoolValue, False);
  Require(PCardinal(@LongBoolValue)^ = $92345679, 'LongBool panic boundary preserves noncanonical bits');

  BitsValue.currency := -123.4567;
  BitsValue.date := 45200.25;
  PByte(@BitsValue.byte_flag)^ := 2;
  PWord(@BitsValue.word_flag)^ := $1234;
  PCardinal(@BitsValue.long_flag)^ := $12345678;
  BitsValue := proof_panic_boundary_samebits_record(BitsValue, False);
  Require((PInt64(@BitsValue.currency)^ = -1234550) and
    (ScalarF64Bits(BitsValue.date) = (ScalarF64Bits(45200.25) xor 1)) and
    (PByte(@BitsValue.byte_flag)^ = 3) and (PWord(@BitsValue.word_flag)^ = $9235) and
    (PCardinal(@BitsValue.long_flag)^ = $92345679),
    'SameBitsRecord panic boundary preserves every field representation');

  FillPattern(@V1, SizeOf(V1));
  V1 := proof_panic_boundary_pod_r1(V1, False);
  Require(V1.bytes[0] = 41, 'ABI size 1 record result');
  FillPattern(@V8, SizeOf(V8));
  V8 := proof_panic_boundary_pod_r8(V8, False);
  Require((V8.bytes[0] = (40 xor $A5)) and (V8.bytes[7] = (47 xor $5A)), 'ABI size 8 record result');
  FillPattern(@V12, SizeOf(V12));
  V12 := proof_panic_boundary_pod_r12(V12, False);
  Require((V12.bytes[0] = (40 xor $A5)) and (V12.bytes[11] = (51 xor $5A)), 'ABI size 12 record result');
  FillPattern(@V16, SizeOf(V16));
  V16 := proof_panic_boundary_pod_r16(V16, False);
  Require((V16.bytes[0] = (40 xor $A5)) and (V16.bytes[15] = (55 xor $5A)), 'ABI size 16 record result');
  FillPattern(@V24, SizeOf(V24));
  V24 := proof_panic_boundary_pod_r24(V24, False);
  Require((V24.bytes[0] = (40 xor $A5)) and (V24.bytes[23] = (63 xor $5A)), 'ABI size 24 record result');
  FillPattern(@V32, SizeOf(V32));
  V32 := proof_panic_boundary_pod_r32(V32, False);
  Require((V32.bytes[0] = (40 xor $A5)) and (V32.bytes[31] = (71 xor $5A)), 'ABI size 32 record result');
  FixedValue.values[0] := 10; FixedValue.values[1] := 20;
  FixedValue.values[2] := 30; FixedValue.values[3] := 40;
  FixedValue := proof_panic_boundary_pod_fixed_array(FixedValue, False);
  Require((FixedValue.values[0] = 11) and (FixedValue.values[1] = 22) and
    (FixedValue.values[2] = 33) and (FixedValue.values[3] = 44),
    'fixed array fields pass through POD record boundary');

  FieldlessValue := proof_panic_boundary_pod_fieldless(Fieldless(0), False);
  Require(Ord(FieldlessValue) = 1, 'fieldless enum value result');
  PayloadValue.Tag := 0;
  PayloadValue := proof_panic_boundary_pod_payload(PayloadValue, False);
  Require((PayloadValue.Tag = 1) and (PayloadValue.NumberValue = $12345678),
    'payload enum variant result');
  OptionValue.Tag := 0; OptionValue.Value := 42;
  OptionValue := proof_panic_boundary_pod_option(OptionValue, False);
  Require((OptionValue.Tag = 0) and (OptionValue.Value = 142), 'Option Some value result');
  OptionValue.Tag := 1; OptionValue.Value := 0;
  OptionValue := proof_panic_boundary_pod_option(OptionValue, False);
  Require((OptionValue.Tag = 0) and (OptionValue.Value = 2026), 'Option None tag result');
  ResultValue.Tag := 0; ResultValue.OkValue := 42;
  ResultValue := proof_panic_boundary_pod_result(ResultValue, False);
  Require((ResultValue.Tag = 0) and (ResultValue.OkValue = 142), 'Result Ok value result');
  ResultValue.Tag := 1; ResultValue.ErrValue := IxError(1);
  ResultValue := proof_panic_boundary_pod_result(ResultValue, False);
  Require((ResultValue.Tag = 1) and (Ord(ResultValue.ErrValue) = 1), 'Result Err remains a value');
  ResultValue.Tag := 2;
  ResultValue := proof_panic_boundary_pod_result(ResultValue, False);
  Require(ResultValue.Tag = 2, 'Result Panic remains a value');
  ResultValue.Tag := 3;
  ResultValue := proof_panic_boundary_pod_result(ResultValue, False);
  Require(ResultValue.Tag = 3, 'Result Null remains a value');

  FillChar(Buffer, SizeOf(Buffer), $A5);
  Written := High(Cardinal); Required := High(UInt64);
  CurrencySentinel := 12.3456; CurrencyValue := CurrencySentinel;
  Status := proof_panic_boundary_samebits_currency_PanicRaw(CurrencyValue, True,
    @CurrencyValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@CurrencyValue, @CurrencySentinel, SizeOf(CurrencySentinel)), 'Currency raw panic status and sentinel');
  DateSentinel := 76543.125; DateValue := DateSentinel;
  Status := proof_panic_boundary_samebits_datetime_PanicRaw(DateValue, True,
    @DateValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@DateValue, @DateSentinel, SizeOf(DateSentinel)), 'TDateTime raw panic sentinel');
  PByte(@ByteSentinel)^ := $A7; ByteBoolValue := ByteSentinel;
  Status := proof_panic_boundary_samebits_byte_bool_PanicRaw(ByteBoolValue, True,
    @ByteBoolValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@ByteBoolValue, @ByteSentinel, SizeOf(ByteSentinel)), 'ByteBool raw panic sentinel');
  PWord(@WordSentinel)^ := $A7B8; WordBoolValue := WordSentinel;
  Status := proof_panic_boundary_samebits_word_bool_PanicRaw(WordBoolValue, True,
    @WordBoolValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@WordBoolValue, @WordSentinel, SizeOf(WordSentinel)), 'WordBool raw panic sentinel');
  PCardinal(@LongSentinel)^ := $A7B8C9DA; LongBoolValue := LongSentinel;
  Status := proof_panic_boundary_samebits_long_bool_PanicRaw(LongBoolValue, True,
    @LongBoolValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@LongBoolValue, @LongSentinel, SizeOf(LongSentinel)), 'LongBool raw panic sentinel');

  BitsSentinel := BitsValue;
  Status := proof_panic_boundary_samebits_record_PanicRaw(BitsValue, True,
    @BitsValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@BitsValue, @BitsSentinel, SizeOf(BitsValue)),
    'SameBitsRecord raw panic sentinel');
  FillPattern(@R1Sentinel, SizeOf(R1Sentinel)); V1 := R1Sentinel;
  Status := proof_panic_boundary_pod_r1_PanicRaw(V1, True, @V1, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@V1, @R1Sentinel, SizeOf(R1Sentinel)), 'R1 raw panic sentinel');
  FillPattern(@R8Sentinel, SizeOf(R8Sentinel)); V8 := R8Sentinel;
  Status := proof_panic_boundary_pod_r8_PanicRaw(V8, True, @V8, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@V8, @R8Sentinel, SizeOf(R8Sentinel)), 'R8 raw panic sentinel');
  FillPattern(@R12Sentinel, SizeOf(R12Sentinel)); V12 := R12Sentinel;
  Status := proof_panic_boundary_pod_r12_PanicRaw(V12, True, @V12, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@V12, @R12Sentinel, SizeOf(R12Sentinel)), 'R12 raw panic sentinel');
  FillPattern(@R16Sentinel, SizeOf(R16Sentinel)); V16 := R16Sentinel;
  Status := proof_panic_boundary_pod_r16_PanicRaw(V16, True, @V16, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@V16, @R16Sentinel, SizeOf(R16Sentinel)), 'R16 raw panic sentinel');
  FillPattern(@R24Sentinel, SizeOf(R24Sentinel)); V24 := R24Sentinel;
  Status := proof_panic_boundary_pod_r24_PanicRaw(V24, True, @V24, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@V24, @R24Sentinel, SizeOf(R24Sentinel)), 'R24 raw panic sentinel');
  FillPattern(@R32Sentinel, SizeOf(R32Sentinel)); V32 := R32Sentinel;
  Status := proof_panic_boundary_pod_r32_PanicRaw(V32, True, @V32, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@V32, @R32Sentinel, SizeOf(R32Sentinel)), 'R32 raw panic sentinel');
  FixedSentinel := FixedValue;
  Status := proof_panic_boundary_pod_fixed_array_PanicRaw(FixedValue, True,
    @FixedValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@FixedValue, @FixedSentinel, SizeOf(FixedValue)), 'FixedArray raw panic sentinel');
  FieldlessSentinel := FieldlessValue;
  Status := proof_panic_boundary_pod_fieldless_PanicRaw(FieldlessValue, True,
    @FieldlessValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and (FieldlessValue = FieldlessSentinel), 'Fieldless raw panic sentinel');
  PayloadSentinel := PayloadValue;
  Status := proof_panic_boundary_pod_payload_PanicRaw(PayloadValue, True,
    @PayloadValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@PayloadValue, @PayloadSentinel, SizeOf(PayloadValue)), 'Payload raw panic sentinel');
  OptionSentinel := OptionValue;
  Status := proof_panic_boundary_pod_option_PanicRaw(OptionValue, True,
    @OptionValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@OptionValue, @OptionSentinel, SizeOf(OptionValue)), 'Option raw panic sentinel');
  ResultSentinel := ResultValue;
  Status := proof_panic_boundary_pod_result_PanicRaw(ResultValue, True,
    @ResultValue, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@ResultValue, @ResultSentinel, SizeOf(ResultValue)), 'Result raw panic sentinel');
  Require((Written = 26) and (Required = 26), 'same-bits and POD diagnostic lengths');
  Require(proof_panic_boundary_broad_calls = BroadBefore + 38,
    'each same-bits and POD body called once');
  Require(proof_panic_boundary_broad_guard_drops = GuardBefore + 38,
    'same-bits and POD guard cleanup');
  Require(proof_panic_boundary_broad_payload_drops = PayloadBefore + 17,
    'same-bits and POD payload cleanup');
  {$R-}{$Q-}
  Writeln('PASS panic boundary samebits=5 pod_records=7 tags=4 calls=38 raw_sentinels=17 panic_once=true guard_cleanup=true payload_cleanup=true');
end;

{$IFDEF CPUX64}
function MatrixCurrencyCallback(Input: Cardinal; RustContext: Pointer): Int64; cdecl;
{$ELSE}
function MatrixCurrencyCallback(Input: Cardinal; RustContext: Pointer): Currency; cdecl;
{$ENDIF}
begin
  Result := 0;
end;

function MatrixRawFunction(Input: Cardinal): Cardinal; cdecl;
begin
  Result := Input xor $55AA55AA;
end;

procedure CheckGeneratedBorrowedAndManaged;
var
  CallsBefore, GuardsBefore, PayloadsBefore: Cardinal;
  Status, Written: Cardinal;
  Required: UInt64;
  Buffer: array[0..63] of Byte;
  U64Sentinel, U64Before: UInt64;
  PtrSentinel, PtrBefore: POpaqueHandle;
  CStrSentinel, CStrBefore: PAnsiChar;
  SliceSentinel, SliceBefore: Slice_u8_;
  StringInput, StringSentinel, StringBefore: TRustUtf8String;
  VecInputRaw: Vec_u32_;
  VecSentinel, VecBefore: Vec_u32_;
  WireInputRaw: Wire_String_;
  WireSentinel, WireBefore: Wire_String_;
  ResultSentinel, ResultBefore: Result_String__IxError_;
  RawCallback: NamedCurrencyCallback;
  FunctionValue, FunctionSentinel: extern__C__fn_u32_____u32;
  InputWords: array[0..0] of Cardinal;
  Caught, CallbackRaised: Boolean;
  MatrixText: UnicodeString;
begin
  CallsBefore := proof_panic_boundary_matrix_calls;
  GuardsBefore := proof_panic_boundary_matrix_guard_drops;
  PayloadsBefore := proof_panic_boundary_matrix_payload_drops;
  MatrixText := 'Kōwhai café 東京';
  Require(proof_panic_boundary_matrix_cstr_input(MatrixText, False) = 14,
    'panic CStrPtr input normal Unicode value');
  Caught := False;
  try
    proof_panic_boundary_matrix_cstr_input(MatrixText, True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'managed CStrPtr input panic');
  Require(proof_panic_boundary_matrix_cstr_output(False) = MatrixText,
    'panic CStrPtr output normal Unicode value');
  Caught := False;
  try
    MatrixText := proof_panic_boundary_matrix_cstr_output(True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'managed CStrPtr output panic skips decode');
  SetLength(ManagedBytes, 3);
  ManagedBytes[0] := 3; ManagedBytes[1] := 5; ManagedBytes[2] := 7;
  Require(proof_panic_boundary_matrix_slice_input(ManagedBytes, False) = 15,
    'panic Slice input explicit sum');
  Caught := False;
  try
    proof_panic_boundary_matrix_slice_input(ManagedBytes, True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'managed Slice input panic');
  ManagedBytes := proof_panic_boundary_matrix_slice_output(False);
  Require((Length(ManagedBytes) = 3) and (ManagedBytes[0] = 4) and
    (ManagedBytes[1] = 5) and (ManagedBytes[2] = 6), 'panic Slice output copy');
  Caught := False;
  try
    ManagedBytes := proof_panic_boundary_matrix_slice_output(True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'managed Slice output panic skips decode');
  ManagedBytes[0] := 1; ManagedBytes[1] := 2; ManagedBytes[2] := 3;
  proof_panic_boundary_matrix_slice_mut(ManagedBytes, False);
  Require((ManagedBytes[0] = 2) and (ManagedBytes[1] = 3) and (ManagedBytes[2] = 4),
    'panic SliceMut normal mutation');
  Caught := False;
  try
    proof_panic_boundary_matrix_slice_mut(ManagedBytes, True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'SliceMut panic diagnostic');
  Require((ManagedBytes[0] = 3) and (ManagedBytes[1] = 4) and (ManagedBytes[2] = 5),
    'SliceMut changes before panic are retained');

  Handle := proof_handle(77);
  Require(proof_panic_boundary_matrix_pointer(Handle, False) = Handle,
    'opaque pointer result preserves identity');
  Require(proof_handle_value(Handle) = 77, 'opaque pointer remains live');
  Require(proof_panic_boundary_matrix_string('seed', False) = 'seed::rust',
    'owned String input and result transformation');
  Caught := False;
  try
    MatrixText := proof_panic_boundary_matrix_string('unused String input', True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'owned String input is transferred and released on panic');
  SetLength(ManagedVec, 3);
  ManagedVec[0] := 10; ManagedVec[1] := 20; ManagedVec[2] := 30;
  ManagedVec := proof_panic_boundary_matrix_vec(ManagedVec, False);
  Require((Length(ManagedVec) = 3) and (ManagedVec[0] = 11) and
    (ManagedVec[1] = 22) and (ManagedVec[2] = 33), 'owned Vec input and result transformation');
  Caught := False;
  try
    ManagedVec := proof_panic_boundary_matrix_vec(ManagedVec, True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'owned Vec input is transferred and released on panic');
  Require(proof_panic_boundary_matrix_wire_string('wire', False) = 'wire::rust',
    'Wire String input and result transformation');
  Caught := False;
  try
    MatrixText := proof_panic_boundary_matrix_wire_string('unused Wire input', True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'owned Wire input is transferred and released on panic');
  FunctionValue := proof_panic_boundary_matrix_fnptr(@MatrixRawFunction, False);
  Require((Pointer(@FunctionValue) = Pointer(@MatrixRawFunction)) and
    (FunctionValue($A5A55A5A) = ($A5A55A5A xor $55AA55AA)),
    'raw function pointer input and result preserve callable address');
  ResultStringValue := proof_panic_boundary_matrix_result_string(0, False);
  Require((ResultStringValue.Tag = 0) and
    (ResultStringValue.OkValue = 'managed ok: Kōwhai café 東京'), 'managed Result String Ok');
  ResultStringValue := proof_panic_boundary_matrix_result_string(1, False);
  Require((ResultStringValue.Tag = 1) and (Ord(ResultStringValue.ErrValue) = 1),
    'managed Result String Err');
  ResultStringValue := proof_panic_boundary_matrix_result_string(2, False);
  Require(ResultStringValue.Tag = 2, 'managed Result String Panic tag remains a value');
  ResultStringValue := proof_panic_boundary_matrix_result_string(3, False);
  Require(ResultStringValue.Tag = 3, 'managed Result String Null tag remains a value');
  Caught := False;
  try
    ResultStringValue := proof_panic_boundary_matrix_result_string(0, True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'managed Result panic skips result decode');

  CallbackProbeInstance := TCallbackProbe.Create;
  try
    NamedCurrencyMethodValue := CallbackProbeInstance.InvokeCurrency;
    NamedCallbackTag := $1234;
    NamedCallbackRaises := False;
    Require(proof_panic_boundary_matrix_callback(
      NamedCurrencyMethodValue, NamedCallbackTag, False) = 'callback result cleanup',
      'callback result owns normal String output');
    NamedCallbackRaises := True;
    CallbackRaised := False;
    try
      proof_panic_boundary_matrix_callback(
        NamedCurrencyMethodValue, NamedCallbackTag, False);
    except
      on E: ECallbackProbe do
        CallbackRaised := E.Message = 'named callback probe failure';
    end;
    Require(CallbackRaised, 'callback exception remains primary with normal owned result');
    CallbackRaised := False;
    try
      proof_panic_boundary_matrix_callback(
        NamedCurrencyMethodValue, NamedCallbackTag, True);
    except
      on E: ECallbackProbe do
        CallbackRaised := E.Message = 'named callback probe failure';
    end;
    Require(CallbackRaised, 'callback exception precedes Rust panic');
    NamedCallbackRaises := False;
    Caught := False;
    try
      proof_panic_boundary_matrix_callback(
        NamedCurrencyMethodValue, NamedCallbackTag, True);
    except
      on E: EDelphiRustPanic do
        Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
    end;
    Require(Caught, 'Rust panic remains primary without callback exception');
  finally
    NamedCallbackRaises := False;
    CallbackProbeInstance.Free;
    CallbackProbeInstance := nil;
  end;

  FillChar(Buffer, SizeOf(Buffer), $A5);
  Written := High(Cardinal); Required := High(UInt64);
  TextBytes := UTF8String('Kōwhai café 東京');
  U64Sentinel := $0123456789ABCDEF; U64Before := U64Sentinel;
  Status := proof_panic_boundary_matrix_cstr_input_PanicRaw(PAnsiChar(TextBytes), True,
    @U64Sentinel, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and (U64Sentinel = U64Before), 'CStrPtr input raw panic result sentinel');
  CStrSentinel := PAnsiChar(Pointer($1234)); CStrBefore := CStrSentinel;
  Status := proof_panic_boundary_matrix_cstr_output_PanicRaw(True, @CStrSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and (CStrSentinel = CStrBefore), 'CStrPtr output raw panic result sentinel');
  SliceValue.Data := @ManagedBytes[0]; SliceValue.Len := Length(ManagedBytes);
  U64Sentinel := $FEDCBA9876543210; U64Before := U64Sentinel;
  Status := proof_panic_boundary_matrix_slice_input_PanicRaw(SliceValue, True,
    @U64Sentinel, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and (U64Sentinel = U64Before), 'Slice input raw panic result sentinel');
  FillChar(SliceSentinel, SizeOf(SliceSentinel), $A5); SliceBefore := SliceSentinel;
  Status := proof_panic_boundary_matrix_slice_output_PanicRaw(True, @SliceSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@SliceSentinel, @SliceBefore, SizeOf(SliceSentinel)),
    'Slice output raw panic result sentinel');
  SliceMutValue.Data := @ManagedBytes[0]; SliceMutValue.Len := Length(ManagedBytes);
  Status := proof_panic_boundary_matrix_slice_mut_PanicRaw(SliceMutValue, True,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require(Status = 3, 'SliceMut raw panic status');
  Require((ManagedBytes[0] = 4) and (ManagedBytes[1] = 5) and (ManagedBytes[2] = 6),
    'SliceMut raw writes remain visible across panic');

  PtrSentinel := POpaqueHandle(Handle); PtrBefore := PtrSentinel;
  Status := proof_panic_boundary_matrix_pointer_PanicRaw(Handle, True, @PtrSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and (PtrSentinel = PtrBefore), 'opaque pointer raw panic result sentinel');
  FillChar(StringInput, SizeOf(StringInput), 0);
  Require(interoptopus_string_create(nil, 0, @StringInput) = 0, 'panic String input setup');
  StringSentinel.Data := Pointer($1234); StringSentinel.Len := $A5A5; StringSentinel.Capacity := $5A5A;
  StringBefore := StringSentinel;
  Status := proof_panic_boundary_matrix_string_PanicRaw(StringInput, True, @StringSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@StringSentinel, @StringBefore, SizeOf(StringSentinel)),
    'String raw panic result sentinel');
  InputWords[0] := $12345678;
  Require(interoptopus_vec_create_99163(@InputWords[0], 1, @VecInputRaw) = 0,
    'panic Vec input setup');
  FillChar(VecSentinel, SizeOf(VecSentinel), $A5); VecBefore := VecSentinel;
  Status := proof_panic_boundary_matrix_vec_PanicRaw(VecInputRaw, True, @VecSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@VecSentinel, @VecBefore, SizeOf(VecSentinel)),
    'Vec raw panic result sentinel');
  FillChar(WireInputRaw, SizeOf(WireInputRaw), 0);
  WireSentinel.Data := Pointer($1234); WireSentinel.Len := $1234; WireSentinel.Capacity := $5678;
  WireBefore := WireSentinel;
  Status := proof_panic_boundary_matrix_wire_string_PanicRaw(WireInputRaw, True, @WireSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@WireSentinel, @WireBefore, SizeOf(WireSentinel)),
    'Wire String raw panic result sentinel');
  FillChar(ResultSentinel, SizeOf(ResultSentinel), $A5); ResultBefore := ResultSentinel;
  Status := proof_panic_boundary_matrix_result_string_PanicRaw(0, True, @ResultSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@ResultSentinel, @ResultBefore, SizeOf(ResultSentinel)),
    'managed Result raw panic result sentinel');
  FillChar(RawCallback, SizeOf(RawCallback), 0);
  RawCallback.Callback := @MatrixCurrencyCallback;
  FillChar(StringSentinel, SizeOf(StringSentinel), $A5); StringBefore := StringSentinel;
  Status := proof_panic_boundary_matrix_callback_PanicRaw(RawCallback, NamedCallbackTag, True,
    @StringSentinel, @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@StringSentinel, @StringBefore, SizeOf(StringSentinel)),
    'NamedCallback owned result raw panic sentinel');
  FunctionSentinel := @MatrixRawFunction;
  Status := proof_panic_boundary_matrix_fnptr_PanicRaw(FunctionValue, True, @@FunctionSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and
    (Pointer(@FunctionSentinel) = Pointer(@MatrixRawFunction)),
    'raw function pointer result panic sentinel');
  Require((Written = 26) and (Required = 26), 'borrowed and managed panic diagnostic lengths');
  Require(proof_panic_boundary_matrix_calls = CallsBefore + 39,
    'borrowed and managed fixture invocation count');
  Require(proof_panic_boundary_matrix_guard_drops = GuardsBefore + 39,
    'borrowed and managed guard cleanup count');
  Require(proof_panic_boundary_matrix_payload_drops = PayloadsBefore + 23,
    'borrowed and managed panic payload cleanup count');
  proof_handle_destroy(Handle);
  Handle := nil;
  ManagedBytes := nil;
  ManagedVec := nil;
  Writeln('PASS panic boundary borrowed=6 managed=5 callbacks=5 fnptr=1 calls=39 raw_sentinels=11 payloads=23 cleanup=true recovery=true');
end;

procedure CheckGeneratedWirePanicBoundary;
var
  CallsBefore, GuardsBefore, PayloadsBefore: Cardinal;
  Status, Written: Cardinal;
  Required: UInt64;
  Buffer: array[0..63] of Byte;
  Caught: Boolean;
  NestedIn, NestedSentinel, NestedBefore: Wire_HashMap_String__Vec_i32___;
  VecMapIn, VecMapSentinel, VecMapBefore: Wire_Vec_HashMap_String__i32___;
  OptionIn, OptionSentinel, OptionBefore: Wire_Option_String__;
  SameBitsIn, SameBitsSentinel, SameBitsBefore: Wire_WireSameBits_;
  RecordIn, RecordSentinel, RecordBefore: Wire_HashMap_RecordKey__i32__;
  MalformedSentinel, MalformedBefore: Wire_WireNested_;
  NestedMap, NestedMapOut: TDictionary<UnicodeString, TArray<Integer>>;
  ManagedVecMap, ManagedVecMapOut: TArray<TDictionary<UnicodeString, Integer>>;
  OptionValue: Option_String;
  RecordMapOut: TDictionary<TWire_RecordKey, Integer>;
  RecordMap: TDictionary<TWire_RecordKey, Integer>;
  Key: TWire_RecordKey;
  Bits: TWire_WireSameBits;
begin
  CallsBefore := proof_panic_boundary_wire_calls;
  GuardsBefore := proof_panic_boundary_wire_guard_drops;
  PayloadsBefore := proof_panic_boundary_wire_payload_drops;

  NestedMap := TDictionary<UnicodeString, TArray<Integer>>.Create;
  try
    NestedMap.Add('oak', TArray<Integer>.Create(3, -2));
    NestedMap.Add('xy', TArray<Integer>.Create(5));
    NestedMapOut := proof_panic_boundary_wire_nested(NestedMap, False);
    try
      Require((NestedMapOut.Count = 2) and
        (NestedMapOut['oak'][0] = 7) and (NestedMapOut['oak'][1] = 3) and
        (NestedMapOut['xy'][0] = 8), 'panic Wire nested Vec/Map explicit transform');
    finally
      NestedMapOut.Free;
    end;
    Caught := False;
    try
      proof_panic_boundary_wire_nested(NestedMap, True);
    except
      on E: EDelphiRustPanic do
        Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
    end;
    Require(Caught, 'panic Wire nested Vec/Map skips decode');
  finally
    NestedMap.Free;
  end;

  SetLength(ManagedVecMap, 2);
  ManagedVecMap[0] := TDictionary<UnicodeString, Integer>.Create;
  ManagedVecMap[1] := TDictionary<UnicodeString, Integer>.Create;
  try
    ManagedVecMap[0].Add('red', 4);
    ManagedVecMap[1].Add('blue', 10);
    ManagedVecMapOut := proof_panic_boundary_wire_vec_map(ManagedVecMap, False);
    try
      Require((Length(ManagedVecMapOut) = 2) and (ManagedVecMapOut[0]['red'] = 7) and
        (ManagedVecMapOut[1]['blue'] = 15), 'panic Wire Vec/Map explicit transform');
    finally
      ManagedVecMapOut[0].Free;
      ManagedVecMapOut[1].Free;
    end;
    Caught := False;
    try
      proof_panic_boundary_wire_vec_map(ManagedVecMap, True);
    except
      on E: EDelphiRustPanic do
        Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
    end;
    Require(Caught, 'panic Wire Vec/Map skips decode');
  finally
    ManagedVecMap[0].Free;
    ManagedVecMap[1].Free;
  end;

  OptionValue.HasValue := True;
  OptionValue.Value := 'seed';
  OptionValue := proof_panic_boundary_wire_option(OptionValue, False);
  Require(OptionValue.HasValue and (OptionValue.Value = 'seed::panic-proof'),
    'panic Wire Option Some transform');
  OptionValue.HasValue := False;
  OptionValue.Value := '';
  OptionValue := proof_panic_boundary_wire_option(OptionValue, False);
  Require(not OptionValue.HasValue, 'panic Wire Option None preserved');
  OptionValue.HasValue := True;
  OptionValue.Value := 'unused';
  Caught := False;
  try
    proof_panic_boundary_wire_option(OptionValue, True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'panic Wire Option skips decode');

  Bits.currency := -123.4567;
  Bits.date := 45200.25;
  PByte(@Bits.byte_flag)^ := 2;
  PWord(@Bits.word_flag)^ := $1234;
  PCardinal(@Bits.long_flag)^ := $12345678;
  Bits := proof_panic_boundary_wire_same_bits(Bits, False);
  Require((PInt64(@Bits.currency)^ = -1234567) and (Bits.date = 45200.25) and
    (PByte(@Bits.byte_flag)^ = 2) and (PWord(@Bits.word_flag)^ = $1234) and
    (PCardinal(@Bits.long_flag)^ = $12345678), 'panic Wire same-bits payload');
  Caught := False;
  try
    proof_panic_boundary_wire_same_bits(Bits, True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'panic Wire same-bits skips decode');

  Key.code := 7;
  Key.flag := 3;
  RecordMap := TDictionary<TWire_RecordKey, Integer>.Create;
  try
    RecordMap.Add(Key, 20);
    Key.code := 2;
    Key.flag := 1;
    RecordMap.Add(Key, 30);
    RecordMapOut := proof_panic_boundary_wire_record_key(RecordMap, False);
    try
      Require((RecordMapOut.Count = 2) and (RecordMapOut[Key] = 33),
        'panic Wire record-key map explicit transform');
      Key.code := 7;
      Key.flag := 3;
      Require(RecordMapOut[Key] = 30, 'panic Wire record-key lookup');
    finally
      RecordMapOut.Free;
    end;
    Caught := False;
    try
      proof_panic_boundary_wire_record_key(RecordMap, True);
    except
      on E: EDelphiRustPanic do
        Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
    end;
    Require(Caught, 'panic Wire record-key map skips decode');
  finally
    RecordMap.Free;
  end;

  Caught := False;
  try
    proof_panic_boundary_wire_malformed(False);
  except
    on E: EInvalidOp do
      Caught := (E.Message = 'Malformed Rust Wire buffer');
  end;
  Require(Caught, 'panic Wire malformed result reports decode failure');
  Caught := False;
  try
    proof_panic_boundary_wire_malformed(True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 3) and (E.Message = '<non-string panic payload>');
  end;
  Require(Caught, 'panic Wire malformed result panic skips decode');

  FillChar(NestedIn, SizeOf(NestedIn), 0);
  FillChar(NestedSentinel, SizeOf(NestedSentinel), $A5);
  NestedBefore := NestedSentinel;
  Status := proof_panic_boundary_wire_nested_PanicRaw(NestedIn, True, @NestedSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@NestedSentinel, @NestedBefore, SizeOf(NestedBefore)),
    'Wire nested raw result sentinel');
  Require((Written = 26) and (Required = 26), 'Wire nested raw panic diagnostic');

  FillChar(VecMapIn, SizeOf(VecMapIn), 0);
  FillChar(VecMapSentinel, SizeOf(VecMapSentinel), $A5);
  VecMapBefore := VecMapSentinel;
  Status := proof_panic_boundary_wire_vec_map_PanicRaw(VecMapIn, True, @VecMapSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@VecMapSentinel, @VecMapBefore, SizeOf(VecMapBefore)),
    'Wire Vec/Map raw result sentinel');

  FillChar(OptionIn, SizeOf(OptionIn), 0);
  FillChar(OptionSentinel, SizeOf(OptionSentinel), $A5);
  OptionBefore := OptionSentinel;
  Status := proof_panic_boundary_wire_option_PanicRaw(OptionIn, True, @OptionSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@OptionSentinel, @OptionBefore, SizeOf(OptionBefore)),
    'Wire Option raw result sentinel');

  FillChar(SameBitsIn, SizeOf(SameBitsIn), 0);
  FillChar(SameBitsSentinel, SizeOf(SameBitsSentinel), $A5);
  SameBitsBefore := SameBitsSentinel;
  Status := proof_panic_boundary_wire_same_bits_PanicRaw(SameBitsIn, True, @SameBitsSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@SameBitsSentinel, @SameBitsBefore, SizeOf(SameBitsBefore)),
    'Wire same-bits raw result sentinel');

  FillChar(RecordIn, SizeOf(RecordIn), 0);
  FillChar(RecordSentinel, SizeOf(RecordSentinel), $A5);
  RecordBefore := RecordSentinel;
  Status := proof_panic_boundary_wire_record_key_PanicRaw(RecordIn, True, @RecordSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@RecordSentinel, @RecordBefore, SizeOf(RecordBefore)),
    'Wire record-key raw result sentinel');

  FillChar(MalformedSentinel, SizeOf(MalformedSentinel), $A5);
  MalformedBefore := MalformedSentinel;
  Status := proof_panic_boundary_wire_malformed_PanicRaw(True, @MalformedSentinel,
    @Buffer[0], SizeOf(Buffer), @Written, @Required);
  Require((Status = 3) and CompareMem(@MalformedSentinel, @MalformedBefore, SizeOf(MalformedBefore)),
    'Wire malformed raw result sentinel');

  Require(proof_panic_boundary_wire_calls = CallsBefore + 19,
    'panic Wire fixture invocation count');
  Require(proof_panic_boundary_wire_guard_drops = GuardsBefore + 19,
    'panic Wire guard cleanup');
  Require(proof_panic_boundary_wire_payload_drops = PayloadsBefore + 12,
    'panic Wire payload cleanup');
  Writeln('PASS panic boundary Wire nested=true vec_map=true option=true samebits=true record_key=true malformed=true calls=19 raw_sentinels=6 panic=12 cleanup=true');
end;

procedure CheckGeneratedTwoStringSetupCleanup;
var
  InputFirst, InputSecond: UnicodeString;
  Manager, RestoredManager: TMemoryManagerEx;
  ExpectedFailure: EOutOfMemory;
  AllocBefore, DeallocBefore: Integer;
  CallsBefore: Cardinal;
  TargetIndex, TargetOrdinal, I: Integer;
  TargetSize: NativeInt;
  Caught: Boolean;
  Value: Cardinal;
begin
  InputFirst := StringOfChar('a', 128);
  InputSecond := StringOfChar('b', 256);
  ExpectedFailure := nil;
  try
    OutOfMemoryError;
  except
    on E: EOutOfMemory do
      ExpectedFailure := E;
  end;
  Require(ExpectedFailure <> nil, 'two-String setup failure preparation');

  GetMemoryManager(SavedMemoryManager);
  Manager := SavedMemoryManager;
  Manager.GetMem := TrackedGetMem;
  Manager.AllocMem := TrackedAllocMem;
  Manager.FreeMem := TrackedFreeMem;
  Manager.ReallocMem := TrackedReallocMem;
  TrackedMemoryBalance := 0;
  GetMemObservedCount := 0;
  ObserveGetMem := True;
  AllocBefore := RustAllocationCount;
  DeallocBefore := RustDeallocationCount;
  CallsBefore := proof_panic_boundary_setup_two_strings_calls;
  SetMemoryManager(Manager);
  try
    Value := proof_panic_boundary_setup_two_strings(InputFirst, InputSecond);
  finally
    ObserveGetMem := False;
    SetMemoryManager(SavedMemoryManager);
  end;
  Require(Value = 384, 'two-String normal carrier setup');
  Require(proof_panic_boundary_setup_two_strings_calls = Cardinal(CallsBefore + 1),
    'two-String normal body called once');
  Require(RustAllocationCount = AllocBefore + 2,
    'two-String normal setup creates two Rust carriers');
  Require(RustDeallocationCount = DeallocBefore + 2,
    'two-String normal call drops both Rust carriers');
  Require(TrackedMemoryBalance = 0, 'two-String normal Delphi temporaries cleaned');
  Require((GetMemObservedCount > 1) and (GetMemObservedCount <= Length(GetMemObservedSizes)),
    'two-String setup allocation sequence observed');

  TargetIndex := -1;
  for I := 0 to GetMemObservedCount - 1 do
    if (TargetIndex = -1) and
      (GetMemObservedRustCounts[I] = AllocBefore + 1) then
      TargetIndex := I;
  Require((TargetIndex > 0) and (TargetIndex < GetMemObservedCount),
    'second UTF8String conversion follows first Rust carrier creation');
  Require(GetMemObservedRustCounts[TargetIndex - 1] = AllocBefore,
    'first Rust carrier is created between observed string conversions');
  TargetSize := GetMemObservedSizes[TargetIndex];
  Require(TargetSize > 0, 'second UTF8String conversion requests a positive allocation');
  TargetOrdinal := 0;
  for I := 0 to TargetIndex do
    if GetMemObservedSizes[I] = TargetSize then
      Inc(TargetOrdinal);
  Require(TargetOrdinal > 0, 'second UTF8String allocation has a targeted size ordinal');

  FailGetMemSize := TargetSize;
  FailGetMemOrdinal := TargetOrdinal;
  FailGetMemHits := 0;
  RustAllocationCountAtFailure := -1;
  TrackedMemoryBalance := 0;
  AllocBefore := RustAllocationCount;
  DeallocBefore := RustDeallocationCount;
  CallsBefore := proof_panic_boundary_setup_two_strings_calls;
  Caught := False;
  SetMemoryManager(Manager);
  try
    try
      Value := proof_panic_boundary_setup_two_strings(InputFirst, InputSecond);
    except
      on E: EOutOfMemory do
        Caught := E = ExpectedFailure;
    end;
  finally
    SetMemoryManager(SavedMemoryManager);
    FailGetMemSize := 0;
    FailGetMemOrdinal := 0;
  end;
  GetMemoryManager(RestoredManager);
  Require(CompareMem(@RestoredManager, @SavedMemoryManager, SizeOf(TMemoryManagerEx)),
    'two-String setup memory manager restored');
  Require(Caught, 'second UTF8String conversion failure injected');
  Require(FailGetMemHits = TargetOrdinal, 'second UTF8String allocation ordinal reached');
  Require(RustAllocationCountAtFailure = AllocBefore + 1,
    'one Rust carrier exists at second conversion failure');
  Require(RustAllocationCount = AllocBefore + 1,
    'only first Rust carrier allocated before setup failure');
  Require(RustDeallocationCount = DeallocBefore + 1,
    'first Rust carrier destroyed after second conversion failure');
  Require(proof_panic_boundary_setup_two_strings_calls = Cardinal(CallsBefore),
    'two-String body not called after setup failure');
  Require(TrackedMemoryBalance = 0,
    'first Delphi UTF8String temporary cleaned after setup failure');
  Writeln('PASS panic boundary setup cleanup two_strings=true second_conversion=true first_rust_alloc=1 first_rust_free=1 body_calls=0 delphi_temp_cleanup=true');
end;

procedure CheckGeneratedCallbackCtorCleanup;
var
  DropsBefore, LiveBefore: Cardinal;
  Caught: Boolean;
  Probe: TCallbackProbe;
  SavedManager, Manager, RestoredManager: TMemoryManagerEx;
  ExpectedAllocationFailure: EOutOfMemory;
begin
  DropsBefore := proof_callback_ctor_service_drops;
  LiveBefore := proof_callback_ctor_service_live;
  Probe := TCallbackProbe.Create;
  try
  ServiceCreationCallbackValue := Probe.InvokeServiceCreation;

  ServiceCreationCallbackRaises := False;
  CallbackCtorResult := TCallbackCtorService.Create(42, ServiceCreationCallbackValue);
  Require((CallbackCtorResult.Tag = 0) and (CallbackCtorResult.OkValue <> nil),
    'native callback service constructor normal result');
  CallbackCtorObject := CallbackCtorResult.OkValue;
  Require(CallbackCtorObject.GetInput = 42, 'native callback service method');
  Require(Pointer(proof_opaque_pointer_echo(POpaqueHandle(CallbackCtorObject.Handle))) =
    CallbackCtorObject.Handle, 'non-ZST service S pointer passes through ordinary free export');
  Require(CallbackCtorObject.Increment(5, False) = 47,
    'non-ZST unique service mutable method');
  Caught := False;
  try
    CallbackCtorObject.Increment(3, True);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 1) and
        (E.Message = 'callback constructor service method diagnostic');
  end;
  Require(Caught, 'non-ZST service method panic translated');
  Caught := False;
  try
    CallbackCtorObject.GetInput;
  except
    on E: EDelphiRustService do
      Caught := True;
  end;
  Require(Caught, 'non-ZST service rejects method after poison');
  CallbackCtorObject.Free;
  CallbackCtorObject := nil;
  Require(proof_callback_ctor_service_drops = DropsBefore + 1,
    'native callback service normal destructor count');
  Require(proof_callback_ctor_service_live = LiveBefore,
    'native callback service normal live count');

  ServiceCreationCallbackRaises := True;
  Caught := False;
  try
    CallbackCtorResult := TCallbackCtorService.Create(43, ServiceCreationCallbackValue);
  except
    on E: ECallbackProbe do
      Caught := E.Message = 'service creation callback failure';
  end;
  Require(Caught, 'native callback constructor preserves callback exception');
  Require(proof_callback_ctor_service_drops = DropsBefore + 2,
    'native callback exception constructor owner destroyed once');
  Require(proof_callback_ctor_service_live = LiveBefore,
    'native callback exception constructor owner is not leaked');

  Caught := False;
  try
    CallbackCtorResult := TCallbackCtorService.Create(High(Cardinal), ServiceCreationCallbackValue);
  except
    on E: ECallbackProbe do
      Caught := E.Message = 'service creation callback failure';
  end;
  Require(Caught, 'native callback exception remains primary over destructor panic');
  Require(proof_callback_ctor_service_drops = DropsBefore + 3,
    'native callback cleanup destructor panic still drops once');
  Require(proof_callback_ctor_service_live = LiveBefore,
    'native callback cleanup destructor panic does not leak owner');

  ServiceCreationCallbackRaises := False;
  CallbackCtorResult := TCallbackCtorService.Create(56, ServiceCreationCallbackValue);
  CallbackCtorObject := CallbackCtorResult.OkValue;
  ServiceCreationCallbackReentryCallbackCtor := True;
  CallbackCtorObject.InvokeCallback(ServiceCreationCallbackValue);
  Require(ServiceCreationMethodBlocked and ServiceCreationCloseBlocked,
    'non-ZST service rejects reentrant method and Close while busy');
  Require(CallbackCtorObject.Handle <> nil, 'rejected non-ZST Close preserves owner');
  Require(CallbackCtorObject.GetInput = 56,
    'non-ZST service remains usable after rejected reentry');
  ServiceCreationCallbackReentryCallbackCtor := False;
  CallbackCtorObject.Free;
  CallbackCtorObject := nil;
  Require(proof_callback_ctor_service_drops = DropsBefore + 4,
    'non-ZST reentrant Close owner drops once');

  CallbackCtorResult := TCallbackCtorService.Create(57, ServiceCreationCallbackValue);
  CallbackCtorObject := CallbackCtorResult.OkValue;
  ServiceCreationCallbackFreeCallbackCtor := True;
  CallbackCtorObject.InvokeCallback(ServiceCreationCallbackValue);
  Require(CallbackCtorObject = nil,
    'non-ZST reentrant Destroy completes after method exit');
  ServiceCreationCallbackFreeCallbackCtor := False;
  Require(proof_callback_ctor_service_drops = DropsBefore + 5,
    'non-ZST reentrant Destroy owner drops once');

  ExpectedAllocationFailure := nil;
  try
    OutOfMemoryError;
  except
    on E: EOutOfMemory do
      ExpectedAllocationFailure := E;
  end;
  Require(ExpectedAllocationFailure <> nil,
    'native callback service allocation-failure setup');
  GetMemoryManager(SavedManager);
  Manager := SavedManager;
  Manager.GetMem := TrackedGetMem;
  Manager.AllocMem := TrackedAllocMem;
  Manager.FreeMem := TrackedFreeMem;
  Manager.ReallocMem := TrackedReallocMem;
  FailGetMemSize := TCallbackCtorService.InstanceSize;
  FailGetMemOrdinal := 1;
  FailGetMemHits := 0;
  TrackedMemoryBalance := 0;
  SetMemoryManager(Manager);
  try
    Caught := False;
    try
      CallbackCtorResult := TCallbackCtorService.Create(72, ServiceCreationCallbackValue);
    except
      on E: EOutOfMemory do
        Caught := E = ExpectedAllocationFailure;
    end;
    Require(Caught, 'native callback service wrapper allocation failure observed');
    Require(FailGetMemHits = 1,
      'native callback service wrapper allocation failure injected once');
    Require(TrackedMemoryBalance = 0,
      'native callback service wrapper allocation failure releases Delphi allocations');
  finally
    SetMemoryManager(SavedManager);
    FailGetMemSize := 0;
    FailGetMemOrdinal := 0;
  end;
  GetMemoryManager(RestoredManager);
  Require(CompareMem(@RestoredManager, @SavedManager, SizeOf(TMemoryManagerEx)),
    'native callback service memory manager restored');
  Require(proof_callback_ctor_service_drops = DropsBefore + 6,
    'native callback service owner cleaned after wrapper allocation failure');
  Require(proof_callback_ctor_service_live = LiveBefore,
    'native callback service owner allocation failure does not leak');
  ServiceCreationCallbackRaises := False;
  Writeln('PASS native service callback_ctor normal=true callback_primary=true owner_drop_once=true secondary_drop_panic=true method_poison=true reentrant_close=true deferred_destroy=true allocation_failure=true no_leak=true');
  finally
    ServiceCreationCallbackRaises := False;
    ServiceCreationCallbackReentryCallbackCtor := False;
    ServiceCreationCallbackFreeCallbackCtor := False;
    Probe.Free;
  end;
end;

procedure CheckGeneratedZstPointerServices;
var
  UniqueDropsBefore, SharedDropsBefore: Cardinal;
  Caught, Rejected: Boolean;
  Probe: TCallbackProbe;
begin
  UniqueDropsBefore := proof_unique_zst_service_drops;
  UniqueZstResultA := TUniqueZstService.Create;
  UniqueZstResultB := TUniqueZstService.Create;
  Require((UniqueZstResultA.Tag = 0) and (UniqueZstResultB.Tag = 0),
    'unique ZST constructors returned owners');
  UniqueZstA := UniqueZstResultA.OkValue;
  UniqueZstB := UniqueZstResultB.OkValue;
  Require((UniqueZstA.Handle <> nil) and (UniqueZstB.Handle <> nil) and
    (UniqueZstA.Handle <> UniqueZstB.Handle), 'unique ZST owners have distinct S pointers');
  Require((UniqueZstA.ReadValue = 41) and (UniqueZstB.ReadValue = 41),
    'unique ZST typed mutable receiver calls');
  Require(Pointer(proof_opaque_pointer_echo(POpaqueHandle(UniqueZstA.Handle))) =
    UniqueZstA.Handle, 'unique service S pointer passes through ordinary free export');
  UniqueZstA.Free;
  UniqueZstB.Free;
  UniqueZstA := nil;
  UniqueZstB := nil;
  Require(proof_unique_zst_service_drops = UniqueDropsBefore + 2,
    'two unique ZST handles each drop exactly once');

  UniqueDropsBefore := proof_unique_zst_service_drops;
  UniqueZstResultA := TUniqueZstService.Create;
  UniqueZstA := UniqueZstResultA.OkValue;
  Caught := False;
  try
    UniqueZstA.PanicMethod;
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 1) and (E.Message = 'unique ZST method diagnostic');
  end;
  Require(Caught, 'unique ZST method panic translated');
  Rejected := False;
  try
    UniqueZstA.ReadValue;
  except
    on E: EDelphiRustService do
      Rejected := True;
  end;
  Require(Rejected, 'unique ZST handle rejects a method after poison');
  UniqueZstA.Free;
  UniqueZstA := nil;
  Require(proof_unique_zst_service_drops = UniqueDropsBefore + 1,
    'poisoned unique ZST owner is consumed once');

  SharedDropsBefore := proof_shared_zst_service_drops;
  SharedZstResultA := TSharedZstService.Create;
  SharedZstResultB := TSharedZstService.Create;
  Require((SharedZstResultA.Tag = 0) and (SharedZstResultB.Tag = 0),
    'shared ZST constructors returned owners');
  SharedZstA := SharedZstResultA.OkValue;
  SharedZstB := SharedZstResultB.OkValue;
  Require((SharedZstA.Handle <> nil) and (SharedZstB.Handle <> nil) and
    (SharedZstA.Handle <> SharedZstB.Handle), 'shared ZST owners have distinct Arc S pointers');
  Require((SharedZstA.ReadValue.Tag = 0) and (SharedZstA.ReadValue.OkValue = 73) and
    (SharedZstB.ReadValue.Tag = 0) and (SharedZstB.ReadValue.OkValue = 73),
    'shared ZST typed readonly receiver calls');
  Require(Pointer(proof_opaque_pointer_echo(POpaqueHandle(SharedZstA.Handle))) =
    SharedZstA.Handle, 'shared service S pointer passes through ordinary free export');
  ResultValue := SharedZstA.WithMode(1);
  Require((ResultValue.Tag = 1) and (Ord(ResultValue.ErrValue) = 1),
    'shared ZST FFI Result Err tag');
  ResultValue := SharedZstA.WithMode(3);
  Require(ResultValue.Tag = 3, 'shared ZST FFI Result Null tag');
  SharedZstA.Close;
  ResultValue := SharedZstA.WithMode(0);
  Require(ResultValue.Tag = 3, 'closed shared ZST call returns FFI Result Null');
  SharedZstB.ArmDropPanic;
  Caught := False;
  try
    SharedZstB.Close;
  except
    on E: EDelphiRustPanic do
      Caught := (E.Status = 1) and
        (E.Message = 'shared ZST destructor diagnostic');
  end;
  Require(Caught, 'shared ZST destructor panic is translated and consumed');
  Require(SharedZstB.Handle = nil, 'shared ZST destructor panic clears the handle');
  SharedZstB.Close;
  SharedZstA.Free;
  SharedZstB.Free;
  SharedZstA := nil;
  SharedZstB := nil;
  Require(proof_shared_zst_service_drops = SharedDropsBefore + 2,
    'two shared ZST handles each drop exactly once');

  SharedDropsBefore := proof_shared_zst_service_drops;
  Probe := TCallbackProbe.Create;
  try
    ServiceCreationCallbackValue := Probe.InvokeServiceCreation;
    SharedZstResultA := TSharedZstService.Create;
    SharedZstObject := SharedZstResultA.OkValue;
    ServiceCreationCallbackReentry := True;
    ServiceCreationCallbackFreeOwner := False;
    SharedZstObject.InvokeCallback(ServiceCreationCallbackValue);
    Require(ServiceCreationMethodBlocked and ServiceCreationCloseBlocked,
      'shared ZST rejects reentrant method and Close while busy');
    Require(SharedZstObject.Handle <> nil, 'rejected reentrant Close preserves owner');
    ResultValue := SharedZstObject.WithMode(0);
    Require((ResultValue.Tag = 0) and (ResultValue.OkValue = 73),
      'shared ZST remains usable after rejected reentry');
    ServiceCreationCallbackReentry := False;
    SharedZstObject.Free;
    SharedZstObject := nil;
    Require(proof_shared_zst_service_drops = SharedDropsBefore + 1,
      'shared ZST reentrant Close case drops once');

    SharedDropsBefore := proof_shared_zst_service_drops;
    SharedZstResultA := TSharedZstService.Create;
    SharedZstObject := SharedZstResultA.OkValue;
    ServiceCreationCallbackFreeOwner := True;
    SharedZstObject.InvokeCallback(ServiceCreationCallbackValue);
    Require(SharedZstObject = nil, 'shared ZST reentrant Destroy completes after method exit');
    ServiceCreationCallbackFreeOwner := False;
    Require(proof_shared_zst_service_drops = SharedDropsBefore + 1,
      'shared ZST reentrant Destroy drops once');
  finally
    ServiceCreationCallbackReentry := False;
    ServiceCreationCallbackFreeOwner := False;
    SharedZstObject.Free;
    SharedZstObject := nil;
    Probe.Free;
  end;
  Writeln('PASS native pointer services unique_zst=2 distinct=2 shared_arc_zst=2 distinct=2 reentrant=true null=true drops_exact=true ordinary_pointer=true');
end;

procedure RunGeneratedPanicBoundary(const Mode: string);
var
  Value: Integer;
  Buffer: TBytes;
  Written: Cardinal;
  Required: UInt64;
  Status: Cardinal;
  ExpectedText: string;
  FirstText, SecondText: string;
  GuardBefore, PayloadBefore: Cardinal;
  ArityBefore: Cardinal;
  ArityCaught: Boolean;
  ProtocolMode: Integer;
  UnitBefore, UnitGuardBefore, UnitPayloadBefore: Cardinal;
  UnitWritten: Cardinal;
  UnitRequired: UInt64;
  UnitStatus: Cardinal;
begin
  if Mode = '--panic-boundary-control-text' then
    CheckGeneratedPanicBoundaryCase(1, 1, 'static diagnostic', 17, 'text')
  else if Mode = '--panic-boundary-control-finally' then
    CheckGeneratedPanicBoundaryCase(1, 1, 'static diagnostic', 17, 'finally')
  else if Mode = '--panic-boundary-control-status' then
    CheckGeneratedPanicBoundaryCase(1, 1, 'static diagnostic', 17, 'status')
  else if Mode = '--panic-boundary-control-payload' then
    CheckGeneratedPanicBoundaryCase(3, 3, '<non-string panic payload>', 26, 'payload')
  else if Mode = '--panic-boundary-control-forwarding' then
    Require(proof_panic_boundary_five(1, 2, 3, 4, 5) = 54321,
      'panic boundary forwarded argument order')
  else if Mode = '--panic-boundary-control-unit-forwarding' then
  begin
    UnitBefore := proof_panic_boundary_unit_calls;
    proof_panic_boundary_unit_pair(1, 2);
    Require(proof_panic_boundary_unit_calls = UnitBefore + 1,
      'unit panic boundary called once');
    Require(proof_panic_boundary_unit_last = 201,
      'unit panic boundary forwarded argument order');
  end
  else if Mode = '--panic-boundary-control-u32-forwarding' then
    CheckGeneratedU32ForwardingControl
  else if Mode = '--panic-boundary-control-scalar-u64-forwarding' then
    Require(proof_panic_boundary_scalar_u64(UInt64($8000000000000000)) = UInt64($8000000000000002),
      'scalar u64 forwarding preserves high-bit value')
  else if Mode <> '--panic-boundary' then
    raise Exception.Create('unknown generated panic-boundary mode');

  if Mode <> '--panic-boundary' then Exit;
  GuardBefore := proof_panic_boundary_guard_drops;
  PayloadBefore := proof_panic_boundary_payload_drops;
  Require(proof_panic_boundary(0) = 42, 'normal generated panic-boundary call');
  Require(proof_panic_boundary_guard_drops = GuardBefore + 1, 'normal generated guard cleanup');
  Require(proof_panic_boundary_payload_drops = PayloadBefore, 'normal generated payload count');
  Require(not proof_panic_boundary_is_panicking, 'normal generated panic state');
  CheckGeneratedPanicBoundaryCase(1, 1, 'static diagnostic', 17);
  CheckGeneratedPanicBoundaryCase(2, 1, 'owned diagnostic', 16);
  CheckGeneratedPanicBoundaryCase(3, 3, '<non-string panic payload>', 26);
  CheckGeneratedPanicBoundaryCase(4, 1, 'unicode diagnostic ' + #$2603, 22);
  CheckGeneratedPanicBoundaryCase(5, 1, 'embedded' + #0 + 'nul', 12);
  CheckGeneratedPanicBoundaryCase(6, 2, StringOfChar('x', 1100), 1100);
  CheckGeneratedPanicBoundaryCase(7, 1, '', 0);

  FirstText := '';
  SecondText := '';
  GuardBefore := proof_panic_boundary_guard_drops;
  PayloadBefore := proof_panic_boundary_payload_drops;
  try proof_panic_boundary(1); except on E: EDelphiRustPanic do FirstText := E.Message; end;
  Require(proof_panic_boundary(0) = 42, 'repeat normal call between translated panics');
  try proof_panic_boundary(2); except on E: EDelphiRustPanic do SecondText := E.Message; end;
  Require((FirstText = 'static diagnostic') and (SecondText = 'owned diagnostic'),
    'same-process panic-normal-panic diagnostics');
  Require(proof_panic_boundary_guard_drops = GuardBefore + 3,
    'same-process panic-normal-panic guard cleanup');
  Require(proof_panic_boundary_payload_drops = PayloadBefore,
    'same-process panic-normal-panic payload cleanup');
  Require(not proof_panic_boundary_is_panicking, 'same-process panic-normal-panic state');

  ArityBefore := proof_panic_boundary_arity_calls;
  Require(proof_panic_boundary_zero = 73, 'zero-input generated panic boundary result');
  Require(proof_panic_boundary_arity_calls = ArityBefore + 1,
    'zero-input generated panic boundary called once');
  ArityCaught := False;
  try
    proof_panic_boundary_zero_panic;
  except
    on E: EDelphiRustPanic do
      ArityCaught := (E.Message = 'zero-input diagnostic') and (E.Status = 1) and
        (E.Written = 21) and (E.Required = 21);
  end;
  Require(ArityCaught, 'zero-input generated panic diagnostic');
  Require(proof_panic_boundary_arity_calls = ArityBefore + 2,
    'zero-input panic boundary called once');
  Require(proof_panic_boundary_pair(3, 4) = 304,
    'two-input generated panic boundary argument order');
  Require(proof_panic_boundary_five(1, 2, 3, 4, 5) = 12345,
    'five-input generated panic boundary argument order');
  Require(proof_panic_boundary_arity_calls = ArityBefore + 4,
    'multi-input panic boundaries called once');

  SetLength(Buffer, 64);
  FillChar(Buffer[0], Length(Buffer), $A5);
  Value := 777;
  Written := High(Cardinal);
  Required := High(UInt64);
  Status := proof_panic_boundary_zero_panic_PanicRaw(@Value, @Buffer[0],
    Cardinal(Length(Buffer)), @Written, @Required);
  Require((Status = 1) and (Value = 777) and (Written = 21) and (Required = 21) and
    (TEncoding.UTF8.GetString(Buffer, 0, Integer(Written)) = 'zero-input diagnostic'),
    'zero-input raw panic preserves result and writes diagnostic');
  Require(proof_panic_boundary_arity_calls = ArityBefore + 5,
    'zero-input raw panic boundary called once');

  Value := 888;
  Written := High(Cardinal);
  Required := High(UInt64);
  Status := proof_panic_boundary_pair_PanicRaw(9, 4, @Value, @Buffer[0],
    Cardinal(Length(Buffer)), @Written, @Required);
  Require((Status = 1) and (Value = 888) and (Written = 23) and (Required = 23) and
    (TEncoding.UTF8.GetString(Buffer, 0, Integer(Written)) = 'ordered pair diagnostic'),
    'two-input raw panic preserves result and ordered diagnostic');
  Require(proof_panic_boundary_arity_calls = ArityBefore + 6,
    'two-input raw panic boundary called once');

  Value := 999;
  Written := High(Cardinal);
  Required := High(UInt64);
  Status := proof_panic_boundary_five_PanicRaw(9, 8, 7, 6, 5, @Value, @Buffer[0],
    Cardinal(Length(Buffer)), @Written, @Required);
  Require((Status = 1) and (Value = 999) and (Written = 29) and (Required = 29) and
    (TEncoding.UTF8.GetString(Buffer, 0, Integer(Written)) = 'ordered five-input diagnostic'),
    'five-input raw panic preserves result and ordered diagnostic');
  Require(proof_panic_boundary_arity_calls = ArityBefore + 7,
    'five-input raw panic boundary called once');

  ArityCaught := False;
  try
    proof_panic_boundary_pair(9, 4);
  except
    on E: EDelphiRustPanic do
      ArityCaught := E.Message = 'ordered pair diagnostic';
  end;
  Require(ArityCaught, 'multi-input panic-normal-panic sequence');
  Require(proof_panic_boundary_arity_calls = ArityBefore + 8,
    'translated two-input panic boundary called once');
  Require(proof_panic_boundary_zero = 73, 'normal zero-input call after multi-input panic');
  Require(proof_panic_boundary_arity_calls = ArityBefore + 9,
    'normal zero-input boundary after panic called once');
  ArityCaught := False;
  try
    proof_panic_boundary_five(9, 8, 7, 6, 5);
  except
    on E: EDelphiRustPanic do
      ArityCaught := E.Message = 'ordered five-input diagnostic';
  end;
  Require(ArityCaught, 'five-input diagnostic after normal recovery');
  Require(proof_panic_boundary_arity_calls = ArityBefore + 10,
    'translated five-input panic boundary called once');
  Require(not proof_panic_boundary_is_panicking, 'multi-input panic state reset');
  CheckGeneratedU32BoundaryCases;
  CheckGeneratedScalarBoundaryCases;
  CheckGeneratedSameBitsAndPOD;
  CheckGeneratedBorrowedAndManaged;
  CheckGeneratedWirePanicBoundary;
  CheckGeneratedTwoStringSetupCleanup;
  CheckGeneratedCallbackCtorCleanup;
  CheckGeneratedZstPointerServices;

  UnitBefore := proof_panic_boundary_unit_calls;
  UnitGuardBefore := proof_panic_boundary_unit_guard_drops;
  UnitPayloadBefore := proof_panic_boundary_unit_payload_drops;
  proof_panic_boundary_unit_zero;
  Require(proof_panic_boundary_unit_calls = UnitBefore + 1,
    'zero-input unit boundary called once');
  Require(proof_panic_boundary_unit_last = 700, 'zero-input unit boundary completed');
  Require(proof_panic_boundary_unit_guard_drops = UnitGuardBefore + 1,
    'zero-input unit guard cleanup');
  Require(proof_panic_boundary_unit_payload_drops = UnitPayloadBefore,
    'zero-input unit normal payload count');

  UnitBefore := proof_panic_boundary_unit_calls;
  UnitGuardBefore := proof_panic_boundary_unit_guard_drops;
  UnitPayloadBefore := proof_panic_boundary_unit_payload_drops;
  proof_panic_boundary_unit_pair(1, 2);
  Require(proof_panic_boundary_unit_calls = UnitBefore + 1,
    'multi-input unit boundary called once');
  Require(proof_panic_boundary_unit_last = 102,
    'multi-input unit boundary ordered argument forwarding');
  Require(proof_panic_boundary_unit_guard_drops = UnitGuardBefore + 1,
    'multi-input unit guard cleanup');
  Require(proof_panic_boundary_unit_payload_drops = UnitPayloadBefore,
    'multi-input unit normal payload count');
  CheckGeneratedPanicUnitCase(False);
  CheckGeneratedPanicUnitCase(True);

  UnitBefore := proof_panic_boundary_unit_calls;
  UnitGuardBefore := proof_panic_boundary_unit_guard_drops;
  UnitPayloadBefore := proof_panic_boundary_unit_payload_drops;
  ArityCaught := False;
  try
    proof_panic_boundary_unit_zero_panic;
  except
    on E: EDelphiRustPanic do
      ArityCaught := E.Message = '<non-string panic payload>';
  end;
  Require(ArityCaught, 'unit panic-normal-panic first diagnostic');
  proof_panic_boundary_unit_zero;
  ArityCaught := False;
  try
    proof_panic_boundary_unit_pair(9, 4);
  except
    on E: EDelphiRustPanic do
      ArityCaught := E.Message = 'ordered unit pair diagnostic';
  end;
  Require(ArityCaught, 'unit panic-normal-panic second diagnostic');
  Require(proof_panic_boundary_unit_calls = UnitBefore + 3,
    'unit panic-normal-panic single invocation counts');
  Require(proof_panic_boundary_unit_guard_drops = UnitGuardBefore + 3,
    'unit panic-normal-panic guard cleanup');
  Require(proof_panic_boundary_unit_payload_drops = UnitPayloadBefore + 1,
    'unit panic-normal-panic payload cleanup');
  Require(proof_panic_boundary_unit_last = 904,
    'unit panic-normal-panic final ordered arguments');
  Require(not proof_panic_boundary_is_panicking, 'unit panic-normal-panic state reset');

  SetLength(Buffer, 64);
  UnitBefore := proof_panic_boundary_unit_calls;
  UnitWritten := High(Cardinal);
  UnitRequired := High(UInt64);
  UnitStatus := proof_panic_boundary_unit_zero_PanicRaw(nil, 0, @UnitWritten, @UnitRequired);
  Require((UnitStatus = 0) and (UnitWritten = 0) and (UnitRequired = 0),
    'raw unit normal status and cleared diagnostics');
  Require(proof_panic_boundary_unit_calls = UnitBefore + 1,
    'raw unit normal called once');
  UnitBefore := proof_panic_boundary_unit_calls;
  FillChar(Buffer[0], Length(Buffer), $A5);
  UnitWritten := High(Cardinal);
  UnitRequired := High(UInt64);
  UnitStatus := proof_panic_boundary_unit_pair_PanicRaw(9, 4, @Buffer[0],
    Cardinal(Length(Buffer)), @UnitWritten, @UnitRequired);
  Require((UnitStatus = 1) and (UnitWritten = 28) and (UnitRequired = 28) and
    (TEncoding.UTF8.GetString(Buffer, 0, Integer(UnitWritten)) = 'ordered unit pair diagnostic'),
    'raw unit panic diagnostics');
  Require(proof_panic_boundary_unit_calls = UnitBefore + 1,
    'raw unit panic called once');
  Require(not proof_panic_boundary_is_panicking, 'raw unit panic state reset');
  UnitBefore := proof_panic_boundary_unit_calls;
  UnitWritten := High(Cardinal);
  UnitRequired := High(UInt64);
  UnitStatus := proof_panic_boundary_unit_pair_PanicRaw(1, 2, nil, 1,
    @UnitWritten, @UnitRequired);
  Require((UnitStatus = 4) and (UnitWritten = 0) and (UnitRequired = 0),
    'raw unit invalid buffer status');
  Require(proof_panic_boundary_unit_calls = UnitBefore,
    'raw unit invalid buffer did not invoke body');
  for ProtocolMode := 0 to 5 do
    CheckGeneratedPanicUnitProtocolCase(ProtocolMode);
  Writeln('PASS generated unit panic boundary normal=2 panic=2 raw_controls=3 protocol_controls=6 ordered=true single_call=true guard_cleanup=true payload_drop=true');

  SetLength(Buffer, 64);
  FillChar(Buffer[0], Length(Buffer), $A5);
  Written := High(Cardinal);
  Required := High(UInt64);
  Status := proof_panic_boundary_PanicRaw(0, @Value, @Buffer[0], Cardinal(Length(Buffer)), @Written, @Required);
  Require((Status = 0) and (Value = 42) and (Written = 0) and (Required = 0),
    'raw normal call clears diagnostic outputs');
  Require(not proof_panic_boundary_is_panicking, 'raw normal panic state');
  Written := High(Cardinal);
  Required := High(UInt64);
  Status := proof_panic_boundary_PanicRaw(2, @Value, @Buffer[0], 16, @Written, @Required);
  Require((Status = 1) and (Written = 16) and (Required = 16) and
    (TEncoding.UTF8.GetString(Buffer, 0, Integer(Written)) = 'owned diagnostic'),
    'raw exact-capacity diagnostic');
  Require(not proof_panic_boundary_is_panicking, 'raw exact-capacity panic state');
  Written := High(Cardinal);
  Required := High(UInt64);
  Status := proof_panic_boundary_PanicRaw(2, @Value, @Buffer[0], 4, @Written, @Required);
  ExpectedText := 'owne';
  Require((Status = 2) and (Written = 4) and (Required = 16) and
    (TEncoding.UTF8.GetString(Buffer, 0, Integer(Written)) = ExpectedText),
    'raw bounded diagnostic truncation');
  Require(not proof_panic_boundary_is_panicking, 'raw bounded panic state');
  Written := High(Cardinal);
  Required := High(UInt64);
  Status := proof_panic_boundary_PanicRaw(4, @Value, nil, 0, @Written, @Required);
  Require((Status = 2) and (Written = 0) and (Required = 22), 'raw zero-capacity diagnostic');
  Require(not proof_panic_boundary_is_panicking, 'raw zero-capacity panic state');
  Written := High(Cardinal);
  Required := High(UInt64);
  Status := proof_panic_boundary_PanicRaw(4, @Value, @Buffer[0], 20, @Written, @Required);
  Require((Status = 2) and (Written = 19) and (Required = 22) and
    (TEncoding.UTF8.GetString(Buffer, 0, Integer(Written)) = 'unicode diagnostic '),
    'raw UTF-8-boundary truncation');
  Require(not proof_panic_boundary_is_panicking, 'raw UTF-8-boundary panic state');
  for ProtocolMode := 0 to 5 do
    CheckGeneratedPanicProtocolCase(ProtocolMode);
  Require(RustAllocationCount = RustDeallocationCount, 'panic-boundary Rust allocation balance');
  Writeln('ALLOC panic-boundary counts allocs=', RustAllocationCount, ' deallocs=', RustDeallocationCount);
  Writeln('PASS generated panic boundary cases=7 raw_controls=5 protocol_controls=6 finally=true payload_drop=true');
  Writeln('PASS generated panic arity zero=2 pair=2 five=2 ordered=true single_call=true unchanged_result=true');
end;

procedure CheckGeneratedTokenReset(Service: TProofTokenService; Control: Boolean);
var
  Rejected: Boolean;
begin
  Rejected := False;
  try
    Service.Call(0);
  except
    on E: EDelphiRustService do
      Rejected := True;
  end;
  Require(Rejected <> Control, 'generated-token-reset');
end;

procedure CheckGeneratedDestructorExceptionPreservation(Control: Boolean);
var
  Service: TProofTokenService;
  Preserved: Boolean;
begin
  Service := TProofTokenService.Create(2);
  Preserved := False;
  try
    try
      try
        Service.Call(1);
      finally
        Service.Free;
      end;
    except
      on E: EDelphiRustPanic do
        Preserved := E.Message = 'service method diagnostic';
    end;
  finally
    Service := nil;
  end;
  Require(Preserved <> Control, 'destructor-exception-preservation');
end;

procedure RunGeneratedServiceLifecycle(const Mode: string);
var
  Service, OtherService: TProofTokenService;
  Caught, FinallyRan: Boolean;
  CallsBefore, ServicesBefore, BuffersBefore: Cardinal;
begin
  if Mode = '--generated-service-lifecycle-control-token-reset' then
  begin
    Service := TProofTokenService.Create(0);
    try
      Service.Close;
      CheckGeneratedTokenReset(Service, True);
    finally
      Service.Free;
    end;
    Exit;
  end;
  if Mode = '--generated-service-lifecycle-control-destructor-preservation' then
  begin
    CheckGeneratedDestructorExceptionPreservation(True);
    Exit;
  end;

  ServicesBefore := proof_service_drops;
  BuffersBefore := proof_service_buffer_drops;
  Caught := False;
  try
    OtherService := TProofTokenService.Create(1);
    OtherService.Free;
  except
    on E: EDelphiRustPanic do
      Caught := (E.Message = 'service constructor diagnostic') and (E.Status = 1);
  end;
  Require(Caught, 'generated constructor panic diagnostic');
  Require(proof_service_drops = ServicesBefore,
    'generated constructor panic publishes no service');
  Require(proof_service_buffer_drops = BuffersBefore + 1,
    'generated constructor panic cleanup');

  Service := TProofTokenService.Create(0);
  OtherService := nil;
  Caught := False;
  try
    OtherService := TProofTokenService.Create(0);
  except
    on E: EDelphiRustService do
      Caught := True;
  end;
  Require(Caught, 'generated busy constructor rejected');
  Require(Service.Call(0) = 8, 'generated busy constructor preserves live service');
  CallsBefore := proof_service_body_calls;
  ServicesBefore := proof_service_drops;
  BuffersBefore := proof_service_buffer_drops;
  Service.Close;
  CheckGeneratedTokenReset(Service, False);
  Service.Close;
  Service.Free;
  Require(proof_service_body_calls = CallsBefore,
    'generated closed call skips Rust body');
  Require(proof_service_drops = ServicesBefore + 1,
    'generated normal close and free dispose once');
  Require(proof_service_buffer_drops = BuffersBefore + 1,
    'generated normal close releases service buffer once');

  Service := TProofTokenService.Create(0);
  CallsBefore := proof_service_body_calls;
  Caught := False;
  FinallyRan := False;
  try
    try
      Service.Call(1);
    finally
      FinallyRan := True;
    end;
  except
    on E: EDelphiRustPanic do
      Caught := (E.Message = 'service method diagnostic') and (E.Status = 1);
  end;
  Require(Caught and FinallyRan, 'generated method panic crosses Delphi finally');
  Require(proof_service_body_calls = CallsBefore + 1,
    'generated panicking method invoked once');
  Require(Service.Call(0) = -2, 'generated poisoned service result');
  Require(proof_service_body_calls = CallsBefore + 1,
    'generated poisoned call skips service body');
  ServicesBefore := proof_service_drops;
  BuffersBefore := proof_service_buffer_drops;
  Service.Close;
  Service.Free;
  Require(proof_service_drops = ServicesBefore + 1,
    'generated poisoned service disposed once');
  Require(proof_service_buffer_drops = BuffersBefore + 1,
    'generated poisoned service buffer released once');

  Service := TProofTokenService.Create(2);
  CallsBefore := proof_service_body_calls;
  ServicesBefore := proof_service_drops;
  BuffersBefore := proof_service_buffer_drops;
  Caught := False;
  FinallyRan := False;
  try
    try
      Service.Close;
    finally
      FinallyRan := True;
    end;
  except
    on E: EDelphiRustPanic do
      Caught := (E.Message = 'service destructor diagnostic') and (E.Status = 1);
  end;
  Require(Caught and FinallyRan, 'generated close translates destructor panic');
  Require(proof_service_drops = ServicesBefore + 1,
    'generated close invokes destructor once');
  Require(proof_service_buffer_drops = BuffersBefore + 1,
    'generated close releases destructor field');
  CheckGeneratedTokenReset(Service, False);
  Service.Close;
  Service.Free;
  Require(proof_service_drops = ServicesBefore + 1,
    'generated destructor-panic close retry does not drop twice');
  Require(proof_service_buffer_drops = BuffersBefore + 1,
    'generated destructor-panic close retry does not release twice');
  Require(proof_service_body_calls = CallsBefore,
    'generated destructor-panic closed call skips Rust body');

  Service := TProofTokenService.Create(2);
  ServicesBefore := proof_service_drops;
  BuffersBefore := proof_service_buffer_drops;
  Caught := False;
  try
    try
      raise EPrimaryLifecycle.Create('primary lifecycle diagnostic');
    finally
      Service.Free;
    end;
  except
    on E: EPrimaryLifecycle do
      Caught := E.Message = 'primary lifecycle diagnostic';
  end;
  Require(Caught, 'generated free preserves primary Delphi exception');
  Require(proof_service_drops = ServicesBefore + 1,
    'generated free suppresses destructor panic after primary exception');
  Require(proof_service_buffer_drops = BuffersBefore + 1,
    'generated free releases destructor field after primary exception');

  ServicesBefore := proof_service_drops;
  BuffersBefore := proof_service_buffer_drops;
  CheckGeneratedDestructorExceptionPreservation(False);
  Require(proof_service_drops = ServicesBefore + 1,
    'generated free after method panic invokes destructor once');
  Require(proof_service_buffer_drops = BuffersBefore + 1,
    'generated free after method panic releases destructor field');

  Service := TProofTokenService.Create(0);
  Require(Service.Call(0) = 8, 'generated fresh service recovers after panics');
  Service.Close;
  Service.Free;
  Require(RustAllocationCount = RustDeallocationCount,
    'generated service lifecycle Rust allocation balance');
  Writeln('ALLOC generated-service-lifecycle counts allocs=', RustAllocationCount,
    ' deallocs=', RustDeallocationCount);
  Writeln('PASS generated service lifecycle constructor_cleanup=true busy_rejection=true normal_close_free=true local_closed_call=true method_poison=true close_panic_consumed=true destructor_exception_preserved=true fresh_recovery=true');
end;

procedure RunServiceDisposal(const Mode: string);
var
  Token, FreshToken: Integer;
  CallsBefore, ServicesBefore, BuffersBefore: Cardinal;
  Caught, FinallyRan: Boolean;
begin
  if Mode = '--service-disposal-control-reuse' then
  begin
    Token := proof_service_create(0);
    Require(Token > 0, 'service reuse control setup');
    Require(proof_service_dispose(Token) = 0, 'service reuse control dispose');
    FreshToken := proof_service_create(0);
    Require(FreshToken > Token, 'service reuse control fresh token');
    Require(proof_service_call(Token, 0) = 8, 'service stale token rejection control');
    Exit;
  end;
  if Mode = '--service-disposal-control-drop' then
  begin
    Token := proof_service_create(2);
    BuffersBefore := proof_service_buffer_drops;
    Caught := False;
    try
      proof_service_dispose(Token);
    except
      on E: EDelphiRustPanic do
        Caught := E.Message = 'service destructor diagnostic';
    end;
    Require(Caught, 'service destructor panic translation control setup');
    Require(proof_service_buffer_drops = BuffersBefore,
      'service destructor field cleanup control');
    Exit;
  end;

  Require((proof_service_call(0, 0) = -1) and (proof_service_dispose(0) = -1),
    'nil service handles rejected');
  BuffersBefore := proof_service_buffer_drops;
  ServicesBefore := proof_service_drops;
  Caught := False;
  try
    proof_service_create(1);
  except
    on E: EDelphiRustPanic do
      Caught := (E.Message = 'service constructor diagnostic') and (E.Status = 1);
  end;
  Require(Caught, 'constructor panic translated');
  Require(proof_service_buffer_drops = BuffersBefore + 1,
    'constructor panic releases acquired buffer');
  Require(proof_service_drops = ServicesBefore,
    'constructor panic does not publish or drop a service');

  Token := proof_service_create(0);
  Require(Token > 0, 'fresh service after failed constructor');
  Require(proof_service_create(0) = -2, 'single-slot registry rejects concurrent service');
  Require(proof_service_call(Token, 0) = 8, 'normal service call');
  Require(proof_service_dispose(Token) = 0, 'normal service disposal');
  Require(proof_service_call(Token, 0) = -1, 'disposed service handle rejected');
  Require(proof_service_dispose(Token) = -1, 'repeated disposal rejected');
  Require(proof_service_drops = ServicesBefore + 1,
    'normal service destructor called once');
  Require(proof_service_buffer_drops = BuffersBefore + 2,
    'normal service buffer released once');

  FreshToken := proof_service_create(0);
  Require(FreshToken > Token, 'service token increases after disposal');
  Require(proof_service_call(Token, 0) = -1,
    'stale token rejected while newer service is live');
  Require(proof_service_dispose(Token) = -1,
    'stale disposal rejected while newer service is live');
  Require(proof_service_call(0, 0) = -1, 'nil method handle rejected while service is live');
  Require(proof_service_dispose(0) = -1, 'nil disposal rejected while service is live');
  Require(proof_service_call(FreshToken, 0) = 8,
    'newer service remains callable after stale token rejection');
  Require(proof_service_dispose(FreshToken) = 0,
    'newer service disposal after stale token rejection');

  Token := proof_service_create(0);
  CallsBefore := proof_service_body_calls;
  Caught := False;
  FinallyRan := False;
  try
    try
      proof_service_call(Token, 1);
    finally
      FinallyRan := True;
    end;
  except
    on E: EDelphiRustPanic do
      Caught := (E.Message = 'service method diagnostic') and (E.Status = 1);
  end;
  Require(Caught and FinallyRan, 'mutating method panic crosses Delphi finally');
  Require(proof_service_body_calls = CallsBefore + 1,
    'mutating method invoked once');
  Require(proof_service_call(Token, 0) = -2,
    'poisoned service rejects another method');
  Require(proof_service_body_calls = CallsBefore + 1,
    'poisoned service rejection skips method body');
  Require(proof_service_dispose(Token) = 0, 'poisoned service remains disposable');
  Require(proof_service_drops = ServicesBefore + 3,
    'poisoned service destructor called once');
  Require(proof_service_buffer_drops = BuffersBefore + 4,
    'poisoned service buffer released once');

  Token := proof_service_create(2);
  ServicesBefore := proof_service_drops;
  BuffersBefore := proof_service_buffer_drops;
  Caught := False;
  FinallyRan := False;
  try
    try
      proof_service_dispose(Token);
    finally
      FinallyRan := True;
    end;
  except
    on E: EDelphiRustPanic do
      Caught := (E.Message = 'service destructor diagnostic') and (E.Status = 1);
  end;
  Require(Caught and FinallyRan, 'destructor panic crosses Delphi finally after handle consumption');
  Require(proof_service_drops = ServicesBefore + 1,
    'panicking service destructor invoked once');
  Require(proof_service_buffer_drops = BuffersBefore + 1,
    'panicking destructor releases owned field');
  Require(proof_service_call(Token, 0) = -1, 'panicking destructor consumes handle');
  Require(proof_service_dispose(Token) = -1, 'panicking destructor cannot be repeated');
  FreshToken := proof_service_create(0);
  Require(FreshToken > Token, 'fresh service token is not reused');
  Require(proof_service_call(FreshToken, 0) = 8, 'fresh service works after drop panic');
  Require(proof_service_dispose(FreshToken) = 0, 'fresh service disposes after drop panic');
  Require(proof_service_body_calls = CallsBefore + 2,
    'valid methods execute once and rejected methods skip the body');
  Require(proof_service_drops = ServicesBefore + 2,
    'all service destructors called once');
  Require(proof_service_buffer_drops = BuffersBefore + 2,
    'all final owned buffers released');

  Require(RustAllocationCount = RustDeallocationCount,
    'service disposal Rust allocation balance');
  Writeln('ALLOC service-disposal counts allocs=', RustAllocationCount,
    ' deallocs=', RustDeallocationCount);
  Writeln('PASS service disposal normal=true constructor_panic_cleanup=true mutation_poison=true poisoned_disposal=true destructor_panic_consumes=true stale_rejected=true fresh_recovery=true finally=true');
end;
{$ENDIF}

begin
  try
{$IFDEF DELPHI_RUST_PANIC_BOUNDARY}
    if (ParamCount = 1) and (Copy(ParamStr(1), 1, Length('--service-disposal')) = '--service-disposal') then
    begin
      RunServiceDisposal(ParamStr(1));
      Halt(0);
    end;
    if (ParamCount = 1) and (Copy(ParamStr(1), 1, Length('--generated-service-lifecycle')) = '--generated-service-lifecycle') then
    begin
      RunGeneratedServiceLifecycle(ParamStr(1));
      Halt(0);
    end;
    if (ParamCount = 1) and (Copy(ParamStr(1), 1, Length('--panic-boundary')) = '--panic-boundary') then
    begin
      RunGeneratedPanicBoundary(ParamStr(1));
      Halt(0);
    end;
{$ENDIF}
    if ParamStr(1) = '--panic' then
    begin
      proof_panic;
      Halt(90);
    end;

    FillPattern(@V1, SizeOf(V1));
    FillPattern(@V2, SizeOf(V2));
    FillPattern(@V3, SizeOf(V3));
    FillPattern(@V4, SizeOf(V4));
    FillPattern(@V5, SizeOf(V5));
    FillPattern(@V6, SizeOf(V6));
    FillPattern(@V7, SizeOf(V7));
    FillPattern(@V12, SizeOf(V12));
    FillPattern(@V16, SizeOf(V16));
    FillPattern(@V24, SizeOf(V24));
    FillPattern(@V32, SizeOf(V32));
    V1 := proof_r1(V1, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    V2 := proof_r2(V2, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    V3 := proof_r3(V3, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    V4 := proof_r4(V4, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    V5 := proof_r5(V5, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    V6 := proof_r6(V6, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    V7 := proof_r7(V7, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    V12 := proof_r12(V12, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    V16 := proof_r16(V16, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    V24 := proof_r24(V24, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    V32 := proof_r32(V32, 123456);
    if proof_last_tag <> 123456 then Halt(40);
    if not PatternOK(@V1, SizeOf(V1)) then Halt(10);
    if not PatternOK(@V2, SizeOf(V2)) then Halt(11);
    if not PatternOK(@V3, SizeOf(V3)) then Halt(12);
    if not PatternOK(@V4, SizeOf(V4)) then Halt(13);
    if not PatternOK(@V5, SizeOf(V5)) then Halt(14);
    if not PatternOK(@V6, SizeOf(V6)) then Halt(15);
    if not PatternOK(@V7, SizeOf(V7)) then Halt(16);
    if not PatternOK(@V12, SizeOf(V12)) then Halt(17);
    if not PatternOK(@V16, SizeOf(V16)) then Halt(18);
    if not PatternOK(@V24, SizeOf(V24)) then Halt(19);
    if not PatternOK(@V32, SizeOf(V32)) then Halt(20);

    V8 := proof_bytes(40, 123456);
    if not PatternOK(@V8, SizeOf(V8)) then Halt(21);
    if proof_last_tag <> 123456 then Halt(40);

    PairValue.a := 7;
    PairValue.b := 9;
    PairValue := proof_pair(PairValue);
    if (PairValue.a <> 9) or (PairValue.b <> 7) then Halt(22);

    FloatValue.first := 1.5;
    FloatValue.second := 2.5;
    FloatValue := proof_float(FloatValue);
    if (Abs(FloatValue.first - 2.5) > 0.001) or
       (Abs(FloatValue.second - 3.5) > 0.001) then Halt(23);

    FillChar(FixedValue, SizeOf(FixedValue), 0);
    FixedValue.values[0] := 1;
    FixedValue.values[1] := 0;
    FixedValue.values[2] := 255;
    FixedValue.values[3] := 123456;
    FixedValue := proof_fixed_array(FixedValue);
    if (FixedValue.values[0] <> 1) or (FixedValue.values[2] <> 255) or
       (FixedValue.values[3] <> 123456) then Halt(24);

    FieldlessValue := proof_fieldless(Fieldless(2));
    if NativeInt(FieldlessValue) <> 2 then Halt(25);

    FillChar(PayloadValue, SizeOf(PayloadValue), 0);
    PayloadValue.Tag := 2;
    PayloadValue.PairValue := 123456;
    PayloadValue := proof_payload(PayloadValue);
    if (PayloadValue.Tag <> 2) or (PayloadValue.PairValue <> 123456) then Halt(26);

    Handle := proof_handle(77);
    if Handle = nil then Halt(27);
    if proof_handle_value(Handle) <> 77 then Halt(28);
    proof_handle_destroy(Handle);

    CurrencyValue := -123.4567;
    if proof_currency(CurrencyValue) <> CurrencyValue then Halt(29);
    DateValue := 45200.25;
    if proof_datetime(DateValue) <> DateValue then Halt(30);
    ByteBoolValue := True;
    if not proof_byte_bool(ByteBoolValue) then Halt(31);
    WordBoolValue := True;
    if not proof_word_bool(WordBoolValue) then Halt(32);
    LongBoolValue := True;
    if not proof_long_bool(LongBoolValue) then Halt(33);
    if proof_same_bits_currency(-1234567) <> -1234567 then Halt(34);
    if proof_same_bits_datetime(45200.25) <> 45200.25 then Halt(35);
    if proof_same_bits_byte_bool(1) <> 1 then Halt(36);
    if proof_same_bits_word_bool(1) <> 1 then Halt(37);
    if proof_same_bits_long_bool(1) <> 1 then Halt(38);
    if proof_add(20, 22) <> 42 then Halt(39);
    Require(PROOF_MAGIC = $A901756, 'constant');
    PackedValue.octet := 7;
    PackedValue.number := 123456;
    PackedValue := proof_packed(PackedValue);
    Require((PackedValue.octet = 7) and (PackedValue.number = 123456), 'packed record');
    TransparentValue := 123456;
    TransparentValue := proof_transparent(TransparentValue);
    Require(TransparentValue = 123456, 'transparent record');
    FillPattern(@AlignedValue, SizeOf(AlignedValue));
    AlignedValue := proof_aligned(AlignedValue);
    Require(PatternOK(@AlignedValue, SizeOf(AlignedValue)), 'aligned record');
    FillChar(PrimitiveValue, SizeOf(PrimitiveValue), 0);
    PrimitiveValue.u8_value := 255;
    PrimitiveValue.i8_value := -100;
    PrimitiveValue.u16_value := 65000;
    PrimitiveValue.i16_value := -30000;
    PrimitiveValue.u32_value := $FEDCBA98;
    PrimitiveValue.i32_value := -123456;
    PrimitiveValue.u64_value := $FEDCBA9876543210;
    PrimitiveValue.i64_value := -1234567890123;
    PrimitiveValue.usize_value := 123456;
    PrimitiveValue.isize_value := -123456;
    PrimitiveValue.f32_value := 1.5;
    PrimitiveValue.f64_value := -42.25;
    PrimitiveValue.bool_value := True;
    PrimitiveValue.char_value := 65;
    PrimitiveResult := proof_primitives(PrimitiveValue);
    Require(PrimitiveResult.u8_value = 255, 'u8');
    Require(PrimitiveResult.i8_value = -100, 'i8');
    Require(PrimitiveResult.u16_value = 65000, 'u16');
    Require(PrimitiveResult.i16_value = -30000, 'i16');
    Require(PrimitiveResult.u32_value = $FEDCBA98, 'u32');
    Require(PrimitiveResult.i32_value = -123456, 'i32');
    Require(PrimitiveResult.u64_value = $FEDCBA9876543210, 'u64');
    Require(PrimitiveResult.i64_value = -1234567890123, 'i64');
    Require(PrimitiveResult.usize_value = 123456, 'usize');
    Require(PrimitiveResult.isize_value = -123456, 'isize');
    Require(PrimitiveResult.f32_value = 1.5, 'f32');
    Require(PrimitiveResult.f64_value = -42.25, 'f64');
    Require(PrimitiveResult.bool_value and (PrimitiveResult.char_value = 65), 'Bool and CChar');
    Require(proof_function_pointer(@AddOne, 41) = 42, 'function pointer result');
    proof_void_function_pointer(@RecordValue, 123456);
    Require(CallbackSeen = 123456, 'void function pointer');
    CallbackValue.Callback := @NamedCallback;
    CallbackValue.Data := @CallbackSeen;
    CallbackValue.&Destructor := nil;
    proof_callback(CallbackValue, 654321);
    Require(CallbackSeen = 654321, 'NamedCallback context');
    Bytes[0] := 0; Bytes[1] := 1; Bytes[2] := 255;
    SliceValue.Data := @Bytes[0]; SliceValue.Len := 3;
    Require(proof_slice(SliceValue) = 256, 'Slice');
    SliceMutValue.Data := @Bytes[0]; SliceMutValue.Len := 3;
    proof_slice_mut(SliceMutValue);
    Require((Bytes[0] = 1) and (Bytes[1] = 2) and (Bytes[2] = 0), 'SliceMut');
    TextBytes := UTF8String('abc');
    Require(proof_str(PAnsiChar(TextBytes)) = 3, 'CStrPtr');
    OptionValue.Tag := 0; OptionValue.Value := 123456;
    OptionValue := proof_option(OptionValue);
    Require((OptionValue.Tag = 0) and (OptionValue.Value = 123456), 'Option Some');
    OptionValue.Tag := 1;
    OptionValue := proof_option(OptionValue);
    Require(OptionValue.Tag = 1, 'Option None');
    ResultValue := proof_result(42);
    Require((ResultValue.Tag = 0) and (ResultValue.OkValue = 42), 'Result Ok');
    ResultValue := proof_result(0);
    Require((ResultValue.Tag = 1) and (Ord(ResultValue.ErrValue) = 1), 'Result Err');
    for Tag := 0 to 3 do
    begin
      ResultValue := proof_result_tag(Tag);
      Require(ResultValue.Tag = Tag, 'Result synthetic tag');
    end;
    ServiceValue := probe_service_create(77);
    Require((ServiceValue.Tag = 0) and (ServiceValue.OkValue <> nil), 'service constructor');
    Require(probe_service_get_input(ServiceValue.OkValue) = 77, 'service method');
    probe_service_destroy(ServiceValue.OkValue);
    PayloadValue.Tag := 0;
    PayloadValue := proof_payload(PayloadValue);
    Require(PayloadValue.Tag = 0, 'payload Empty ordinal');
    PayloadValue.Tag := 1; PayloadValue.NumberValue := $FEDCBA98;
    PayloadValue := proof_payload(PayloadValue);
    Require((PayloadValue.Tag = 1) and (PayloadValue.NumberValue = $FEDCBA98), 'payload Number');
    Require((Ord(proof_fieldless(Fieldless(0))) = 0) and (Ord(proof_fieldless(Fieldless(1))) = 1), 'fieldless ordinals');
    Require(interoptopus_string_create(PAnsiChar(TextBytes), Length(TextBytes), @TextValue) = 0, 'String create');
    TextValue := proof_string(TextValue);
    Require((TextValue.Len = 3) and CompareMem(TextValue.Data, PAnsiChar(TextBytes), 3), 'String raw carrier');
    Require(interoptopus_string_clone(@TextValue, @TextClone) = 0, 'String clone');
    Require(interoptopus_string_destroy(TextValue) = 0, 'String destroy');
    Require(interoptopus_string_destroy(TextClone) = 0, 'String clone destroy');
    VecInput[0] := 0; VecInput[1] := 1; VecInput[2] := 255;
    Require(interoptopus_vec_create_99163(@VecInput[0], 3, @VecValue) = 0, 'Vec create');
    VecValue := proof_vec(VecValue);
    Require((VecValue.Len = 3) and CompareMem(VecValue.Data, @VecInput[0], SizeOf(VecInput)), 'Vec raw carrier');
    Require(interoptopus_vec_destroy_32740(VecValue) = 0, 'Vec destroy');
    WireData := PByte(interoptopus_wire_create_75623(3, @WireLen, @WireCapacity));
    Require((WireData <> nil) and (WireLen = 3) and (WireCapacity >= 3), 'Wire raw carrier');
    WireData[0] := 1; WireData[1] := 2; WireData[2] := 3;
    interoptopus_wire_destroy_78044(PRust_Byte(WireData), WireLen, WireCapacity);
    WireValue.Data := interoptopus_wire_create_75623(4, @WireValue.Len, @WireValue.Capacity);
    Require(WireValue.Data <> nil, 'Wire typed carrier create');
    PCardinal(WireValue.Data)^ := $12345678;
    WireValue := proof_wire(WireValue);
    Require((WireValue.Len = 4) and (PCardinal(WireValue.Data)^ = $12345678), 'Wire typed carrier return');
    interoptopus_wire_destroy_78044(WireValue.Data, WireValue.Len, WireValue.Capacity);
    BitsValue.currency := -123.4567;
    BitsValue.date := 45200.25;
    PByte(@BitsValue.byte_flag)^ := 2;
    PWord(@BitsValue.word_flag)^ := $1234;
    PCardinal(@BitsValue.long_flag)^ := $12345678;
    BitsValue := proof_same_bits_record(BitsValue);
    Require((PInt64(@BitsValue.currency)^ = -1234567) and (BitsValue.date = 45200.25), 'samebits numeric fields');
    Require((PByte(@BitsValue.byte_flag)^ = 2) and (PWord(@BitsValue.word_flag)^ = $1234) and (PCardinal(@BitsValue.long_flag)^ = $12345678), 'samebits boolean field representations');
    PByte(@ByteBoolValue)^ := 2;
    ByteBoolValue := proof_byte_bool(ByteBoolValue);
    Require((PByte(@ByteBoolValue)^ = 2) and ByteBoolValue, 'ByteBool representation');
    PWord(@WordBoolValue)^ := $1234;
    WordBoolValue := proof_word_bool(WordBoolValue);
    Require((PWord(@WordBoolValue)^ = $1234) and WordBoolValue, 'WordBool representation');
    PCardinal(@LongBoolValue)^ := $12345678;
    LongBoolValue := proof_long_bool(LongBoolValue);
    Require((PCardinal(@LongBoolValue)^ = $12345678) and LongBoolValue, 'LongBool representation');
    Require(not proof_byte_bool(False) and not proof_word_bool(False) and not proof_long_bool(False), 'samebits false');

    if ParamStr(1) = '--full' then
    begin
      ManagedText := proof_string_Managed('Kōwhai café 東京');
      Require(ManagedText = 'Kōwhai café 東京', 'managed UnicodeString');
      Require(proof_string_Managed('') = '', 'managed empty string');
      Require(proof_str_Managed('Kōwhai café 東京') = 14, 'managed CStrPtr');
      Require(proof_str_Managed('') = 0, 'managed empty CStrPtr');
      Require(proof_cstr_output_Managed = 'Kōwhai café 東京', 'managed CStrPtr output');
      ResultStringValue := proof_result_string_Managed(1);
      Require((ResultStringValue.Tag = 0) and
        (ResultStringValue.OkValue = 'Kōwhai café 東京'), 'managed Result String Ok');
      ResultStringValue := proof_result_string_Managed(0);
      Require((ResultStringValue.Tag = 1) and (Ord(ResultStringValue.ErrValue) = 1),
        'managed Result String Err');
      ResultStringValue := proof_result_string_Managed(2);
      Require(ResultStringValue.Tag = 2, 'managed Result String Panic');
      ResultStringValue := proof_result_string_Managed(3);
      Require(ResultStringValue.Tag = 3, 'managed Result String Null');
      Require(proof_wire_string_Managed('Kōwhai café 東京') = 'Kōwhai café 東京::rust',
        'managed Wire String transformation');
      ResultWireValue := proof_result_wire_Managed(0);
      Require((ResultWireValue.Tag = 0) and
        (ResultWireValue.OkValue.title = 'Kōwhai café 東京') and
        (Length(ResultWireValue.OkValue.values) = 3) and
        (ResultWireValue.OkValue.values[0] = 1) and
        (ResultWireValue.OkValue.values[1] = -2) and
        (ResultWireValue.OkValue.values[2] = 3) and
        ResultWireValue.OkValue.maybe.HasValue and
        (ResultWireValue.OkValue.maybe.Value = 'ok'), 'managed Result Wire Ok');
      ResultWireValue := proof_result_wire_Managed(1);
      Require((ResultWireValue.Tag = 1) and (Ord(ResultWireValue.ErrValue) = 1),
        'managed Result Wire Err');
      ResultWireValue := proof_result_wire_Managed(2);
      Require(ResultWireValue.Tag = 2, 'managed Result Wire Panic');
      ResultWireValue := proof_result_wire_Managed(3);
      Require(ResultWireValue.Tag = 3, 'managed Result Wire Null');

      SetLength(ManagedSignedVec, 3);
      ManagedSignedVec[0] := 1; ManagedSignedVec[1] := -2; ManagedSignedVec[2] := 3;
      ManagedSignedVec := proof_wire_vec_Managed(ManagedSignedVec);
      Require((Length(ManagedSignedVec) = 3) and (ManagedSignedVec[0] = 11) and
        (ManagedSignedVec[1] = 8) and (ManagedSignedVec[2] = 13),
        'managed Wire Vec transformation');
      ManagedOption.HasValue := True;
      ManagedOption.Value := '';
      ManagedOption := proof_wire_option_Managed(ManagedOption);
      Require(ManagedOption.HasValue and (ManagedOption.Value = '::rust'),
        'managed Wire Option Some empty transformation');
      ManagedOption.HasValue := False;
      ManagedOption.Value := '';
      ManagedOption := proof_wire_option_Managed(ManagedOption);
      Require(not ManagedOption.HasValue, 'managed Wire Option None transformation');

      SetLength(ManagedVec, 3);
      ManagedVec[0] := 0; ManagedVec[1] := 1; ManagedVec[2] := 255;
      ManagedVec := proof_vec_Managed(ManagedVec);
      Require((Length(ManagedVec) = 3) and (ManagedVec[0] = 0) and
        (ManagedVec[1] = 1) and (ManagedVec[2] = 255), 'managed Vec');
      ManagedVec := proof_vec_Managed(nil);
      Require(Length(ManagedVec) = 0, 'managed empty Vec');

      SetLength(ManagedI32Vec, 3);
      ManagedI32Vec[0] := 1; ManagedI32Vec[1] := -2; ManagedI32Vec[2] := 3;
      ManagedI32Vec := proof_vec_i32_Managed(ManagedI32Vec);
      Require((Length(ManagedI32Vec) = 3) and (ManagedI32Vec[0] = 11) and
        (ManagedI32Vec[1] = 8) and (ManagedI32Vec[2] = 13), 'managed Vec i32');
      ManagedI32Vec := nil;

      SetLength(ManagedBytes, 3);
      ManagedBytes[0] := 0; ManagedBytes[1] := 1; ManagedBytes[2] := 255;
      Require(proof_slice_Managed(ManagedBytes) = 256, 'managed Slice');
      proof_slice_mut_Managed(ManagedBytes);
      Require((ManagedBytes[0] = 1) and (ManagedBytes[1] = 2) and
        (ManagedBytes[2] = 0), 'managed SliceMut');
      ManagedBytes := proof_slice_output_Managed;
      Require((Length(ManagedBytes) = 3) and (ManagedBytes[0] = 4) and
        (ManagedBytes[1] = 5) and (ManagedBytes[2] = 6), 'managed Slice output');
      ManagedBytes := proof_slice_mut_output_Managed;
      Require((Length(ManagedBytes) = 3) and (ManagedBytes[0] = 7) and
        (ManagedBytes[1] = 8) and (ManagedBytes[2] = 9), 'managed SliceMut output');
      ManagedBytes := nil;
      Require(proof_slice_Managed(ManagedBytes) = 0, 'managed empty Slice');
      proof_slice_mut_Managed(ManagedBytes);
      Writeln('AC4 managed wrappers passed');

      proof_service_call_count_reset;
      WorldResult := TProbeService.World;
      Require((WorldResult.Tag = 0) and (WorldResult.OkValue <> nil), 'World constructor');
      try
        Require(WorldResult.OkValue.GetInput = 42, 'World constructor value');
      finally
        WorldResult.OkValue.Free;
      end;
      FromInputResult := TProbeService.FromInput(81);
      Require((FromInputResult.Tag = 0) and (FromInputResult.OkValue <> nil), 'FromInput constructor');
      try
        Require(FromInputResult.OkValue.GetInput = 81, 'FromInput constructor value');
      finally
        FromInputResult.OkValue.Free;
      end;
      ServiceResult := TProbeService.Create(77);
      Require((ServiceResult.Tag = 0) and (ServiceResult.OkValue <> nil), 'managed service constructor');
      ServiceObject := ServiceResult.OkValue;
      Require(ServiceObject.GetInput = 77, 'managed service method');
      ResultValue := ServiceObject.TryValue(0);
      Require((ResultValue.Tag = 1) and (Ord(ResultValue.ErrValue) = 1), 'managed Result Err');
      Require(proof_service_call_count = 1, 'service call count');
      ResultValue := ServiceObject.TryValue(2);
      Require(ResultValue.Tag = 2, 'managed service Panic tag');
      ResultValue := ServiceObject.TryValue(3);
      Require(ResultValue.Tag = 3, 'managed service Null tag');
      Require(proof_service_call_count = 3, 'service synthetic tag calls');
      ServiceObject.Clear;
      ResultValue := ServiceObject.TryValue(1);
      Require(ResultValue.Tag = 3, 'managed nil Result Null');
      Require(proof_service_call_count = 3, 'nil service did not call Rust');
      ServiceObject.Destroy;
      ResultValue := proof_result_tag(2);
      Require(ResultValue.Tag = 2, 'managed synthetic Panic tag');
      ResultValue := proof_result_tag(3);
      Require(ResultValue.Tag = 3, 'managed synthetic Null tag');
      Writeln('AC5 managed Result and nil service passed');
      Writeln('PASS service constructor names Create World FromInput');

      FillChar(ReturningCallbackValue, SizeOf(ReturningCallbackValue), 0);
      ReturningCallbackValue.Callback := @TCallbackProbe.InvokeRaw;
      ReturningCallbackValue.Data := @DestructorSeen;
      ReturningCallbackValue.&Destructor := @CallbackDestructor;
      CallbackRaises := False;
      CallbackNested := False;
      CallbackNestedRaises := False;
      CallbackNestedActive := False;
      CallbackProbeInstance := TCallbackProbe.Create;
      ReturningMethodValue := CallbackProbeInstance.Invoke;
      NamedR8MethodValue := CallbackProbeInstance.InvokeR8;
      NamedCurrencyMethodValue := CallbackProbeInstance.InvokeCurrency;
      NamedCallbackTag := $11223344;
      NamedCallbackRaises := False;
      proof_callback_drop_reset;
      Require(proof_named_callback_shapes_Managed(NamedR8MethodValue,
        NamedCurrencyMethodValue, NamedCallbackTag) = 1,
        'named callback 8-byte return bits');
      Require((proof_named_r8_valid = 1) and (proof_named_currency_valid = 1),
        'named callback Rust return validation');
      Require((proof_callback_drop_count = 1) and (proof_callback_result = 1),
        'named callback success Drop and result');
      NamedCallbackRaises := True;
      proof_callback_drop_reset;
      MalformedRaised := False;
      try
        proof_named_callback_shapes_Managed(NamedR8MethodValue,
          NamedCurrencyMethodValue, NamedCallbackTag);
      except
        on E: ECallbackProbe do
          MalformedRaised := (E.Message = 'named callback probe failure');
      end;
      Require(MalformedRaised, 'named callback exception class and message');
      Require((proof_callback_drop_count = 1) and (proof_callback_result = 0) and
        (proof_named_r8_valid = 0) and (proof_named_currency_valid = 0),
        'named callback exception zero outcome and Drop');
      NamedCallbackRaises := False;
      DestructorSeen := 0;
      DestructorContextSeen := nil;
      CallbackInvocationCount := 0;
      proof_callback_drop_reset;
      Require(proof_callback_drop(ReturningCallbackValue, 40) = 41, 'raw callback result and destructor');
      Require(proof_callback_drop_count = 1, 'callback Drop guard');
      Require(proof_callback_result = 41, 'raw callback result observed by Rust');
      Require(DestructorSeen = 1, 'callback context destructor');
      Require(DestructorContextSeen = @DestructorSeen, 'callback destructor context');
      Require(CallbackInvocationCount = 1, 'callback method invocation count');
      CallbackNested := True;
      DestructorSeen := 0;
      CallbackInvocationCount := 0;
      CallbackDataSeen := Pointer(1);
      proof_callback_drop_reset;
      Require(proof_callback_drop_Managed(ReturningMethodValue, 40) = 42, 'managed method callback result');
      Require(proof_callback_drop_count = 2, 'nested callback Drop guards');
      Require(proof_callback_result = 42, 'managed callback result observed by Rust');
      Require(CallbackDataSeen = nil, 'managed callback context data');
      Require(CallbackInvocationCount = 2, 'nested callback method invocation count');
      CallbackNestedRaises := True;
      DestructorSeen := 0;
      CallbackInvocationCount := 0;
      proof_callback_drop_reset;
      MalformedRaised := False;
      try
        proof_callback_drop_Managed(ReturningMethodValue, 40);
      except
        on E: ECallbackProbe do
          MalformedRaised := (E.Message = 'callback probe failure');
      end;
      Require(MalformedRaised, 'nested callback exception class and message');
      Require(proof_callback_drop_count = 2, 'nested callback Rust Drops before reraising');
      Require(proof_callback_result = 0, 'nested callback zero result observed by Rust');
      Require(CallbackInvocationCount = 2, 'nested callback exception suppression');

      PairFirstMethodValue := CallbackProbeInstance.InvokePairFirst;
      PairSecondMethodValue := CallbackProbeInstance.InvokePairSecond;
      CallbackDataSeen := Pointer(1);
      CallbackInvocationCount := 0;
      PairSecondInvocationCount := 0;
      proof_callback_drop_reset;
      MalformedRaised := False;
      try
        proof_callback_pair_Managed(PairFirstMethodValue, PairSecondMethodValue, 40);
      except
        on E: ECallbackProbe do
          MalformedRaised := (E.Message = 'callback probe failure');
      end;
      Require(MalformedRaised, 'two-callback first exception preserved');
      Require(proof_callback_drop_count = 1, 'two-callback Rust Drop before reraising');
      Require((proof_callback_pair_first_result = 0) and
        (proof_callback_pair_second_result = 0) and (proof_callback_result = 0),
        'two-callback zero results observed by Rust');
      Require((CallbackInvocationCount = 1) and (PairSecondInvocationCount = 0),
        'two-callback second callback suppressed');
      Require(CallbackDataSeen = nil, 'two-callback managed context');
      CallbackNestedRaises := False;
      CallbackNested := False;
      CallbackRaises := False;
      proof_callback_drop_reset;
      CallbackDataSeen := Pointer(1);
      Require(proof_callback_drop_Managed(ReturningMethodValue, 40) = 41,
        'callback pending error isolation');
      Require(proof_callback_drop_count = 1, 'callback pending error Drop isolation');
      Require(proof_callback_result = 41, 'callback success result observed by Rust');
      Require(CallbackDataSeen = nil, 'callback context restored after exception');
      CallbackNested := False;
      CallbackRaises := True;
      DestructorSeen := 0;
      CallbackInvocationCount := 0;
      proof_callback_drop_reset;
      MalformedRaised := False;
      try
        proof_callback_drop_Managed(ReturningMethodValue, 40);
      except
        on E: ECallbackProbe do
        begin
          MalformedRaised := (E.Message = 'callback probe failure');
        end;
      end;
      Require(MalformedRaised, 'callback exception class and message');
      Require(proof_callback_drop_count = 1, 'callback Rust Drop before reraising');
      Require(proof_callback_result = 0, 'callback zero result observed before reraising');
      Require(CallbackDataSeen = nil, 'callback context after exception');
      Require(CallbackInvocationCount = 1, 'callback method exception invocation count');
      proof_callback_drop_reset;
      DestructorSeen := 0;
      CallbackInvocationCount := 0;
      MalformedRaised := False;
      try
        proof_callback_repeat_Managed(ReturningMethodValue, 40);
      except
        on E: ECallbackProbe do
          MalformedRaised := (E.Message = 'callback probe failure');
      end;
      Require(MalformedRaised and (proof_callback_drop_count = 1) and
        (CallbackInvocationCount = 1), 'repeated callback suppression');
      Require(proof_callback_result = 0, 'repeated callback zero result observed by Rust');
      Require(CallbackDataSeen = nil, 'repeated callback context suppression');
      CallbackRaises := False;
      CallbackProbeInstance.Free;
      CallbackProbeInstance := nil;
      Writeln('AC6 callback containment and Drop passed');

      ManagedMap := TDictionary<UnicodeString, TArray<Integer>>.Create;
      try
        ManagedMapOut := proof_wire_map_Managed(ManagedMap);
        try
          Require(ManagedMapOut.Count = 0, 'managed empty map');
        finally
          ManagedMapOut.Free;
        end;
        SetLength(ManagedMapValues, 3);
        ManagedMapValues[0] := 1; ManagedMapValues[1] := -2; ManagedMapValues[2] := 3;
        ManagedMap.Add('東京', ManagedMapValues);
        ManagedMap.Add('', nil);
        ManagedMapOut := proof_wire_map_Managed(ManagedMap);
        try
          Require(ManagedMapOut.Count = 2, 'managed map count');
          Require(ManagedMapOut.TryGetValue('東京', ManagedMapValues), 'managed map key');
          Require((Length(ManagedMapValues) = 3) and (ManagedMapValues[0] = 11) and
            (ManagedMapValues[1] = 8) and (ManagedMapValues[2] = 13), 'managed map value');
          Require(ManagedMapOut.TryGetValue('', ManagedMapValues) and
            (Length(ManagedMapValues) = 0), 'managed empty map value');
        finally
          ManagedMapOut.Free;
        end;
      finally
        ManagedMap.Free;
      end;

      SetLength(ManagedVecMap, 2);
      ManagedVecMap[0] := TDictionary<UnicodeString, Integer>.Create;
      ManagedVecMap[0].Add('first', 1);
      ManagedVecMap[1] := TDictionary<UnicodeString, Integer>.Create;
      ManagedVecMap[1].Add('second', 2);
      ManagedVecMapOut := proof_wire_vec_map_Managed(ManagedVecMap);
      try
        Require((Length(ManagedVecMapOut) = 2) and
          ManagedVecMapOut[0].TryGetValue('first', FoundValue) and (FoundValue = 11) and
          ManagedVecMapOut[1].TryGetValue('second', FoundValue) and (FoundValue = 12),
          'managed Vec map values');
      finally
        for InnerMapOut in ManagedVecMapOut do
          InnerMapOut.Free;
        ManagedVecMapOut := nil;
      end;
      for InnerMapOut in ManagedVecMap do
        InnerMapOut.Free;
      ManagedVecMap := nil;

      NestedMap := TDictionary<UnicodeString, TDictionary<UnicodeString, Integer>>.Create;
      try
        InnerMap := TDictionary<UnicodeString, Integer>.Create;
        InnerMap.Add('inner', 42);
        NestedMap.Add('outer', InnerMap);
        NestedMapOut := proof_wire_nested_map_Managed(NestedMap);
        try
          Require(NestedMapOut.TryGetValue('outer', InnerMapOut) and
            InnerMapOut.TryGetValue('inner', FoundValue) and (FoundValue = 43), 'managed nested map');
        finally
          for InnerMapOut in NestedMapOut.Values do
            InnerMapOut.Free;
          NestedMapOut.Free;
        end;
        InnerMap.Free;
      finally
        NestedMap.Free;
      end;

      NestedValue.Title := 'Kōwhai café 東京';
      SetLength(NestedValue.Values, 3);
      NestedValue.Values[0] := 1; NestedValue.Values[1] := -2; NestedValue.Values[2] := 3;
      NestedValue.Maybe.HasValue := True;
      NestedValue.Maybe.Value := '';
      NestedValue := proof_wire_nested_Managed(NestedValue);
      Require((NestedValue.Title = 'Kōwhai café 東京::rust') and (Length(NestedValue.Values) = 3) and
        (NestedValue.Values[0] = 2) and (NestedValue.Values[1] = -1) and
        (NestedValue.Values[2] = 4) and NestedValue.Maybe.HasValue and
        (NestedValue.Maybe.Value = '::rust'), 'managed nested Wire and Option');
      NestedValue.Maybe.HasValue := False;
      NestedValue.Maybe.Value := '';
      NestedValue := proof_wire_nested_Managed(NestedValue);
      Require(not NestedValue.Maybe.HasValue, 'managed Wire Option None');

      FillChar(Key1, SizeOf(Key1), 0);
      Key1.Code := 7; Key1.Flag := 2;
      FillChar(Key2, SizeOf(Key2), $A5);
      Key2.Code := 7; Key2.Flag := 2;
      Require(TEqualityComparer<TWire_RecordKey>.Default.Equals(Key1, Key2), 'record key equality');
      Require(TEqualityComparer<TWire_RecordKey>.Default.GetHashCode(Key1) =
        TEqualityComparer<TWire_RecordKey>.Default.GetHashCode(Key2), 'record key hash');
      RecordMap := TDictionary<TWire_RecordKey, Integer>.Create;
      try
        RecordMap.Add(Key1, 123456);
        RecordMapOut := proof_wire_record_map_Managed(RecordMap);
        try
          Require(RecordMapOut.TryGetValue(Key2, FoundValue) and (FoundValue = 123556), 'record key map lookup');
        finally
          RecordMapOut.Free;
        end;
      finally
        RecordMap.Free;
      end;

      FillChar(OuterKey1, SizeOf(OuterKey1), 0);
      OuterKey1.Inner.Code := 7;
      OuterKey1.Inner.Flag := 2;
      OuterKey1.Trailing := $3344;
      PByte(NativeUInt(@OuterKey1) + 5)^ := $11;
      PByte(NativeUInt(@OuterKey1) + 10)^ := $22;
      FillChar(OuterKey2, SizeOf(OuterKey2), $A5);
      OuterKey2.Inner.Code := 7;
      OuterKey2.Inner.Flag := 2;
      OuterKey2.Trailing := $3344;
      PByte(NativeUInt(@OuterKey2) + 5)^ := $33;
      PByte(NativeUInt(@OuterKey2) + 10)^ := $44;
      Require(TEqualityComparer<TWire_OuterRecordKey>.Default.Equals(OuterKey1, OuterKey2),
        'outer record key equality ignores transitive padding');
      Require(TEqualityComparer<TWire_OuterRecordKey>.Default.GetHashCode(OuterKey1) =
        TEqualityComparer<TWire_OuterRecordKey>.Default.GetHashCode(OuterKey2),
        'outer record key hash ignores transitive padding');
      OuterRecordMap := TDictionary<TWire_OuterRecordKey, Integer>.Create;
      try
        OuterRecordMap.Add(OuterKey1, 123456);
        OuterRecordMapOut := proof_wire_outer_record_map_Managed(OuterRecordMap);
        try
          Require(OuterRecordMapOut.TryGetValue(OuterKey2, FoundValue) and (FoundValue = 123556),
            'outer record key map lookup');
        finally
          OuterRecordMapOut.Free;
        end;
      finally
        OuterRecordMap.Free;
      end;

      BitsWireValue.currency := -123.4567;
      BitsWireValue.date := 45200.25;
      PByte(@BitsWireValue.byte_flag)^ := 2;
      PWord(@BitsWireValue.word_flag)^ := $1234;
      PCardinal(@BitsWireValue.long_flag)^ := $12345678;
      BitsWireValue := proof_wire_same_bits_Managed(BitsWireValue);
      Require((PInt64(@BitsWireValue.currency)^ = -1234567) and
        (BitsWireValue.date = 45200.25) and (PByte(@BitsWireValue.byte_flag)^ = 2) and
        (PWord(@BitsWireValue.word_flag)^ = $1234) and
        (PCardinal(@BitsWireValue.long_flag)^ = $12345678), 'managed Wire same-bits');

      RequireMalformedWireCleanup;
      Writeln('AC8 Wire ownership and record keys passed');
      Writeln('AC9 same-bits Wire values passed');
      Writeln('ALLOC counts allocs=', RustAllocationCount, ' deallocs=', RustDeallocationCount);
    end;
    Writeln('AC2 raw declarations passed');
  except
    on E: Exception do
    begin
      Writeln('ProofHost FAIL ', E.ClassName, ': ', E.Message);
      Halt(2);
    end;
  end;
end.
