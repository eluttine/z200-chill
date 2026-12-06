M: MODULE
  NEWMODE S = STRUCT(x INT, y INT);
  BEGIN
    DCL s S;
    DCL n INT;
    s.x := 1;
    n := s.y;
  END;
END M;
