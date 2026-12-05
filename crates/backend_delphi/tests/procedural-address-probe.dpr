program ProcAddressProbe;
{$APPTYPE CONSOLE}
uses System.SysUtils;
type
  TCallback = procedure(Input: Cardinal); cdecl;
  TFunction = function(Input: Cardinal): Cardinal; cdecl;
  TFunctionEnclosing = record Prefix: Byte; Value: TFunction; Next: Pointer; end;
  TEnclosing = record Prefix: Byte; Value: TCallback; Next: Pointer; end;
  TCarrier = record Callback: TCallback; Data: Pointer; &Destructor: TCallback; end;
var
  Enclosing: TEnclosing;
  FunctionEnclosing: TFunctionEnclosing;
  Carrier: TCarrier;
procedure Probe(Input: Cardinal); cdecl;
begin
end;
function FunctionProbe(Input: Cardinal): Cardinal; cdecl;
begin
  Result := Input;
end;
begin
  FunctionEnclosing.Value := @FunctionProbe;
  if PPointer(@@FunctionEnclosing.Value)^ <> Pointer(@FunctionProbe) then Halt(4);
  Writeln('function_value_offset=', NativeUInt(@@FunctionEnclosing.Value) - NativeUInt(@FunctionEnclosing));
  Enclosing.Value := @Probe;
  Carrier.Callback := @Probe;
  Carrier.&Destructor := @Probe;
  if PPointer(@@Enclosing.Value)^ <> Pointer(@Probe) then Halt(1);
  if PPointer(@@Carrier.Callback)^ <> Pointer(@Probe) then Halt(2);
  if PPointer(@@Carrier.&Destructor)^ <> Pointer(@Probe) then Halt(3);
  Writeln('pointer_size=', SizeOf(Pointer));
  Writeln('value_offset=', NativeUInt(@@Enclosing.Value) - NativeUInt(@Enclosing));
  Writeln('value_next_gap=', NativeUInt(@Enclosing.Next) - NativeUInt(@@Enclosing.Value));
  Writeln('callback_offset=', NativeUInt(@@Carrier.Callback) - NativeUInt(@Carrier));
  Writeln('destructor_data_gap=', NativeUInt(@@Carrier.&Destructor) - NativeUInt(@Carrier.Data));
  Writeln('PASS @@ addresses procedural variable storage');
end.