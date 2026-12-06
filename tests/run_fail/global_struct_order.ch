M: MODULE
  NEWMODE S = STRUCT(x INT, y INT);
  DCL s S;
  DCL n INT;
  n := s.y;
  s.y := 2;
END M;
