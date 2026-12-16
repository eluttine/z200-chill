M: MODULE
  Count: PROC () RETURNS (INT);
    DCL j INT INIT := 0;
    Again: j := j + 1;
    IF j < 3 THEN
      GOTO Again;
    FI;
    RETURN (j);
  END Count;

  DCL i INT INIT := 0;
  DCL skipped INT INIT := 0;

  Loop: i := i + 1;
  IF i < 5 THEN
    GOTO Loop;
  FI;

  GOTO After;
  skipped := 1;
  After: ASSERT skipped = 0;

  ASSERT i = 5;
  ASSERT Count() = 3;

  WRITELINE("goto ok");
END M;
