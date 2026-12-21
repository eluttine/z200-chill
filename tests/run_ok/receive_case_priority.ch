M: MODULE
  SIGNAL a = (INT);
  SIGNAL b = (INT);
  DCL gate EVENT;
  DCL got INT INIT := 0;

  Receiver: PROCESS ();
    DELAY gate;
    RECEIVE CASE
      (a IN n):
        got := n;
      (b IN n):
        got := n;
    ESAC;
    ASSERT got = 2;
  END Receiver;

  Sender: PROCESS ();
    SEND a(1) PRIORITY 1;
    SEND b(2) PRIORITY 5;
    CONTINUE gate;
  END Sender;

  START Receiver();
  START Sender();
END M;
