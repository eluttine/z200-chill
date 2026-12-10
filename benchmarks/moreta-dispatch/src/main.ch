M: MODULE
  NEWMODE Counter = MODULE BODY
    DCL value LONG_INT INIT := 0;

    Add: PROC (n LONG_INT);
      value := value + n;
    END Add;

    Get: PROC () RETURNS (LONG_INT);
      RESULT value;
    END Get;
  END Counter;

  DCL line CHARS;
  DCL n INT;
  DCL i INT;
  DCL c Counter;
  DCL output TEXT(64);

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    c.Add(LONG_INT(i));
  OD;

  WRITETEXT(output, "%C", c.Get());
  WRITELINE(output);
END M;
