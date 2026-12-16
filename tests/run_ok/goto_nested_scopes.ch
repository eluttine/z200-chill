M: MODULE
  DCL result INT INIT := 0;
  DCL log INT INIT := 0;

  DO FOR i := 1 TO 10;
    BEGIN
      DCL local CHARS(8) VARYING;
      local := "x";
      IF i = 3 THEN
        result := i;
        GOTO AfterLoop;
      FI;
    END;
  OD;

  AfterLoop: ASSERT result = 3;

  BEGIN
    GOTO AfterHandler;
  END
  ON (OVERFLOW):
    log := 99;
  END;

  AfterHandler: BEGIN
    CAUSE other;
  END
  ON (other):
    log := 2;
  END;
  ASSERT log = 2;

  AFTER MILLISECS(50) IN
    GOTO AfterTiming;
  TIMEOUT
    log := 99;
  END;

  AfterTiming: ASSERT log = 2;
  WRITELINE("goto nested scopes ok");
END M;
