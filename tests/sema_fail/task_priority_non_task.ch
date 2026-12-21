M: MODULE
  NEWMODE P = MODULE BODY
    Set: PROC (n INT);
    END Set;
  END P;
  DCL p P;
  p.Set(1) PRIORITY 5;
END M;
