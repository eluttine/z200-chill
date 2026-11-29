A: MODULE
  DCL value INT INIT := 0;
  P: PROCESS();
    value := 1;
  END P;
  START P();
  ASSERT value = 1;
END A;

B: MODULE
  DCL value INT INIT := 0;
  P: PROCESS();
    value := 2;
  END P;
  START P();
  ASSERT value = 2;
END B;
