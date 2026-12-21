M: MODULE
  NEWMODE T = TASK BODY
    Set: PROC (n INT);
    END Set;
  END T;
  DCL t T;
  t.Set(1) PRIORITY TRUE;
END M;
