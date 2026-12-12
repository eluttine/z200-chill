M: MODULE
  DCL line CHARS;
  DCL n INT;
  DCL i INT;
  DCL caught INT INIT := 0;
  DCL output TEXT(64);

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    BEGIN
      CAUSE raised;
      caught := caught + 1000000;
    END
    ON (raised):
      caught := caught + 1;
    END;
  OD;

  WRITETEXT(output, "%C", caught);
  WRITELINE(output);
END M;
