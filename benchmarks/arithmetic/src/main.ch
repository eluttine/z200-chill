M: MODULE
  SYN n = 20000000;
  DCL i INT;
  DCL sum INT INIT := 0;

  DO FOR i := 1 TO n;
    sum := (sum + i) MOD 1000000007;
  OD;

  ASSERT sum = 8600000;
  WRITELINE("arithmetic ok");
END M;
