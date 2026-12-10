M: MODULE
  DCL line CHARS;
  DCL n INT;
  DCL i INT;
  DCL x FLOAT INIT := 1.0;
  DCL checksum INT INIT := 0;
  DCL output TEXT(64);

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    x := x * 1.000001 + 0.5;
    IF x > 1000000.0 THEN
      x := x / 2.0;
      checksum := checksum + 1;
    FI;
  OD;

  WRITETEXT(output, "%C", checksum);
  WRITELINE(output);
END M;
