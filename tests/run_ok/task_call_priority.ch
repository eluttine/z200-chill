M: MODULE
  DCL gate EVENT;
  DCL first INT INIT := 0;
  DCL second INT INIT := 0;
  DCL processed INT INIT := 0;

  NEWMODE Worker = TASK BODY
    Hold: PROC ();
      DELAY gate;
    END Hold;
    Record: PROC (n INT);
      IF first = 0 THEN
        first := n;
      ELSE
        second := n;
      FI;
      processed +:= 1;
    END Record;
  END Worker;

  DCL w Worker;
  w.Hold();
  w.Record(1) PRIORITY 1;
  w.Record(2) PRIORITY 5;
  CONTINUE gate;
  DO WHILE processed < 2;
  OD;
  ASSERT first = 2 AND second = 1;
  WRITELINE("task priority ok");
END M;
