M: MODULE
  SIGNAL done;
  DCL count INT INIT := 0;
  DCL steps INT INIT := 0;
  DCL j INT;

  Worker: PROCESS ();
    DCL i INT;
    DO FOR i := 1 TO 4;
      count := count + 1;
    OD;
    SEND done;
  END Worker;

  START Worker();
  DO FOR j := 1 TO 4;
    steps := steps + 1;
  OD;

  RECEIVE CASE
    (done):
      ASSERT count = 4;
      ASSERT steps = 4;
  ESAC;
END M;
