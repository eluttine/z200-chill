M: MODULE
  NEWMODE S = STRUCT(x INT, y INT);
  DCL s S;
  DCL n INT;
  s.x := 1;
  n := s.y;
END M;
