M: MODULE
  NEWMODE I1 = INTERFACE
    GRANT x, P;
    DCL x INT;
    P: PROC () INCOMPLETE END;
  END I1;

  NEWMODE I2 = INTERFACE BASED_ON I1
    GRANT y;
    DCL y INT;
  END I2;

  NEWMODE T = MODULE SPEC
    GRANT x, y, P;
    DCL x INT;
    DCL y INT;
    P: PROC () END;
  END T;
  NEWMODE T = MODULE BODY IMPLEMENTS I2
    DCL x INT INIT := 1;
    DCL y INT INIT := 2;
    P: PROC ();
    END P;
  END T;

  DCL t T;
  ASSERT t.x + t.y = 3;
  WRITELINE("interface chain ok");
END M;
