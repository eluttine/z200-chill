M: MODULE
  NEWMODE I = INTERFACE
    GRANT Inner, x;
    NEWMODE Inner = STRUCT(a INT);
    DCL x INT;
  END I;

  NEWMODE T = MODULE SPEC
    GRANT Inner, x;
    NEWMODE Inner = STRUCT(a INT);
    DCL x INT;
  END T;
  NEWMODE T = MODULE BODY IMPLEMENTS I
    NEWMODE Inner = STRUCT(a INT);
    DCL x INT INIT := 5;
  END T;

  DCL t T;
  DCL v T!Inner;
  v.a := 3;
  ASSERT v.a = 3;
  ASSERT t.x = 5;
  WRITELINE("interface mode ok");
END M;
