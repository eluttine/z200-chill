M: MODULE
  DCL e EVENT;
  P: PROCESS ();
    DELAY e;
  END P;
  START P();
  STOP;
  WRITELINE("after stop");
END M;
