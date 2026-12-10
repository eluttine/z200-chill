M: MODULE
  DCL line CHARS;
  DCL n INT;
  DCL i INT;
  DCL value INT;
  DCL sum LONG_INT INIT := 0;
  DCL text TEXT(64);
  DCL output TEXT(64);

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    WRITETEXT(text, "%C", i);
    READTEXT(text, "%C", value);
    sum := sum + LONG_INT(value);
  OD;

  WRITETEXT(output, "%C", sum);
  WRITELINE(output);
END M;
