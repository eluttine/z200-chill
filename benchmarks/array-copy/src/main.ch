M: MODULE
  SYN slots = 500000;

  DCL source ARRAY (1:slots) LONG_INT;
  DCL target ARRAY (1:slots) LONG_INT;
  DCL line CHARS;
  DCL n INT;
  DCL i INT;
  DCL sum LONG_INT INIT := 0;
  DCL output TEXT(64);

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    source(i) := LONG_INT(i) * 3;
  OD;

  DO FOR i := 1 TO n;
    target(i) := source(i);
  OD;

  DO FOR i := 1 TO n;
    source(i) := 0;
  OD;

  DO FOR i := 1 TO n;
    sum := sum + target(i);
  OD;

  WRITETEXT(output, "%C", sum);
  WRITELINE(output);
END M;
