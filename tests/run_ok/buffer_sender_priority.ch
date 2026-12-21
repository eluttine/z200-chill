M: MODULE
  DCL b BUFFER(1) INT;
  DCL about1 INT INIT := 0;
  DCL about2 INT INIT := 0;
  DCL dummy INT INIT := 0;
  DCL v1 INT INIT := 0;
  DCL v2 INT INIT := 0;
  DCL v3 INT INIT := 0;

  Sender1: PROCESS ();
    about1 := 1;
    SEND b(10) PRIORITY 1;
  END Sender1;

  Sender2: PROCESS ();
    about2 := 1;
    SEND b(20) PRIORITY 5;
  END Sender2;

  Receiver: PROCESS ();
    DCL r INT;
    DO WHILE about1 = 0 OR about2 = 0;
    OD;
    DO FOR i := 1 TO 5;
      dummy +:= 1;
    OD;
    RECEIVE CASE
      (b IN r):
        v1 := r;
    ESAC;
    RECEIVE CASE
      (b IN r):
        v2 := r;
    ESAC;
    RECEIVE CASE
      (b IN r):
        v3 := r;
    ESAC;
    ASSERT v1 = 1 AND v2 = 20 AND v3 = 10;
  END Receiver;

  SEND b(1);
  START Sender1();
  START Sender2();
  START Receiver();
END M;
