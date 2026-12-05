unit ProofStartupDiagnostics;

interface

implementation

uses
  System.SysUtils;

var
  PreviousRaiseObserver: Pointer;
  Active: Boolean;

procedure ObserveStartupException(Record_: System.PExceptionRecord);
var
  Raised: TObject;
begin
  if (Record_.ExceptionCode = $0EEDFADE) and (Record_.NumberParameters >= 2) then
  begin
    Raised := TObject(Record_.ExceptionInformation[1]);
    if Raised is Exception then
      if Pos('Rust API guard mismatch in InteroptopusDelphiProof:', Exception(Raised).Message) = 1 then
      begin
        Writeln(Raised.ClassName, ': ', Exception(Raised).Message);
        Flush(Output);
      end;
  end;
  if PreviousRaiseObserver <> nil then
    System.TRaiseExceptObjProc(PreviousRaiseObserver)(Record_);
end;

initialization
  Active := ParamStr(1) = '--guard-diagnostic';
  if Active then
  begin
    PreviousRaiseObserver := System.RaiseExceptObjProc;
    System.RaiseExceptObjProc := @ObserveStartupException;
  end;

finalization
  if Active then
    System.RaiseExceptObjProc := PreviousRaiseObserver;

end.
