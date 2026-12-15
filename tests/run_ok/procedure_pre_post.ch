M: MODULE
  DCL pre_failed INT INIT := 0;
  DCL post_failed INT INIT := 0;

  Check: PROC (x INT) RETURNS (INT) PRE (x > 0) POST (x > 0);
    RETURN (x + 1);
  END Check;

  Bad: PROC () RETURNS (INT) POST (local > 0);
    DCL local INT;
    local := -1;
    RETURN (1);
  END Bad;

  ASSERT Check(2) = 3;

  BEGIN
    DCL r INT;
    r := Check(0);
  END
  ON (PREFAIL):
    pre_failed := 1;
  END;
  ASSERT pre_failed = 1;

  BEGIN
    DCL r INT;
    r := Bad();
  END
  ON (POSTFAIL):
    post_failed := 1;
  END;
  ASSERT post_failed = 1;

  WRITELINE("prepost ok");
END M;
