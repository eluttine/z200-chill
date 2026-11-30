-- Region object modes: component method calls are mutually exclusive per object.
M: MODULE
  NEWMODE Counter = REGION BODY
    DCL x INT INIT := 0;

    Inc: PROC ();
      DCL tmp INT;
      tmp := x;
      tmp := tmp + 1;
      x := tmp;
    END Inc;

    Get: PROC () RETURNS (INT);
      RESULT x;
    END Get;
  END Counter;

  DCL c Counter;
  DCL done BUFFER(2) INT;

  Worker: PROCESS ();
    DCL i INT;
    DO FOR i := 1 TO 5;
      c.Inc();
    OD;
    SEND done(1);
  END Worker;

  Checker: PROCESS ();
    DCL v INT;
    RECEIVE CASE
      (done IN v):
    ESAC;
    RECEIVE CASE
      (done IN v):
    ESAC;
    ASSERT c.Get() = 10;
  END Checker;

  START Worker();
  START Worker();
  START Checker();
END M;
