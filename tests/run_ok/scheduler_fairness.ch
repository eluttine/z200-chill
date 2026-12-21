M: MODULE
  DCL stop INT INIT := 0;
  DCL spinner_count INT INIT := 0;
  DCL stopper_steps INT INIT := 0;

  Spinner: PROCESS ();
    DO WHILE stop = 0;
      spinner_count +:= 1;
    OD;
  END Spinner;

  Stopper: PROCESS ();
    DCL i INT;
    DO FOR i := 1 TO 5;
      stopper_steps +:= 1;
    OD;
    ASSERT spinner_count > 0;
    stop := 1;
  END Stopper;

  START Spinner();
  START Stopper();
END M;
