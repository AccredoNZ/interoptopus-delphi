program ZlibDemo;
{$APPTYPE CONSOLE}

uses System.SysUtils, ZlibRs;

var
  Source, Compressed, Restored: TBytes;
  Written: NativeUInt;
begin
  Source := TEncoding.UTF8.GetBytes('Hello from Delphi and zlib-rs');
  SetLength(Compressed, zlib_compress_bound(Length(Source)));
  if zlib_compress(PRust_Byte(Source), Length(Source), PRust_Byte(Compressed), Length(Compressed), @Written) <> 0 then
    raise Exception.Create('Compression failed');
  SetLength(Compressed, Written);
  SetLength(Restored, Length(Source));
  if zlib_decompress(PRust_Byte(Compressed), Length(Compressed), PRust_Byte(Restored), Length(Restored), @Written) <> 0 then
    raise Exception.Create('Decompression failed');
  SetLength(Restored, Written);
  if TEncoding.UTF8.GetString(Restored) <> TEncoding.UTF8.GetString(Source) then
    raise Exception.Create('Restored text differs');
  Writeln(TEncoding.UTF8.GetString(Restored));
  Writeln('Compressed ', Length(Source), ' bytes into ', Length(Compressed), ' bytes');
end.
