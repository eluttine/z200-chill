M: MODULE
  SIGNAL done;
  DCL log INT INIT := 0;

  NEWMODE T = TASK BODY
    TaskCheck: PROC ();
      BEGIN
        DCL q INSTANCE;
        q := THIS;
      END
      ON (THIS_FAIL):
        SEND done;
      END;
    END TaskCheck;
  END T;

  DCL t T;
  DCL p INSTANCE;

  Who: PROC () RETURNS (INSTANCE);
    RETURN THIS;
  END Who;

  Worker: PROCESS ();
    DCL q INSTANCE;
    q := THIS;
    q := Who();
  END Worker;

  TaskCaller: PROCESS ();
    t.TaskCheck();
  END TaskCaller;

  Checker: PROCESS ();
    RECEIVE CASE
      (done):
    ESAC;
    ASSERT log = 1;
  END Checker;

  BEGIN
    p := THIS;
  END
  ON (THIS_FAIL):
    log := 1;
  END;
  ASSERT log = 1;

  START Worker();
  START TaskCaller();
  START Checker();
END M;
