SYNMODE Top = MODULE SPEC
  SYN Length = 10_000;
  DCL Value INT;
END Top;

M: MODULE
  SYN A = 1;
  SYN B INT = 2, C = 3;
  SYN D, E BOOL = TRUE, F = FALSE;
  SYN local = 4;
END M;
