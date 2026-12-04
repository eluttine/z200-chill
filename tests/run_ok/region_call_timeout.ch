M: MODULE
  SIGNAL done;
  DCL stop INT INIT := 0;
  DCL timed_out INT INIT := 0;

  NEWMODE R = REGION BODY
    Hold: PROC ();
      CYCLE MILLISECS(1) IN
        IF stop = 1 THEN
          EXIT;
        FI;
      END;
    END Hold;

    Ping: PROC ();
    END Ping;
  END R;

  DCL r R;

  Holder: PROCESS ();
    r.Hold();
  END Holder;

  Tester: PROCESS ();
    AFTER MILLISECS(5) DELAY IN
      r.Ping();
    TIMEOUT
      stop := 1;
      timed_out := 1;
    END;
    SEND done;
  END Tester;

  Checker: PROCESS ();
    RECEIVE CASE
      (done):
    ESAC;
    ASSERT timed_out = 1;
  END Checker;

  START Holder();
  START Tester();
  START Checker();
END M;
