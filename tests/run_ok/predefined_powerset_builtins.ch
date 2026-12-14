M: MODULE
  DCL ints POWERSET INT;
  DCL chars POWERSET CHAR;
  DCL flags POWERSET BOOL;

  ints := [1, 3, 2];
  chars := ['A':'C'];
  flags := [TRUE];

  ASSERT CARD(ints) = 3;
  ASSERT MAX(ints) = 3;
  ASSERT MIN(ints) = 1;
  ASSERT MAX(chars) = 'C';
  ASSERT MIN(chars) = 'A';
  ASSERT MAX(flags) = TRUE;
  ints := [];
  ASSERT CARD(ints) = 0;
  WRITELINE("powerset builtins ok");
END M;
